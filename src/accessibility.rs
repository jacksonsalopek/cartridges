//! A small AT-SPI application and window expose polite announcements through
//! the user's assistive technology. GPUI controls have no individual nodes.
//! Keep all D-Bus operations on a worker with its own GLib thread context.

use anyhow::{Context, Result, ensure};
use gio::{DBusCallFlags, DBusConnection, DBusConnectionFlags, DBusNodeInfo};
use glib::{
    Variant,
    variant::{ObjectPath, ToVariant},
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

const REGISTRY: &str = "org.a11y.atspi.Registry";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
const WINDOW: &str = "/org/a11y/atspi/accessible/window";
const CACHE: &str = "/org/a11y/atspi/cache";
const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const APPLICATION: &str = "org.a11y.atspi.Application";
const EVENT: &str = "org.a11y.atspi.Event.Object";
const NAME: &str = "Cartridges";

pub struct Accessibility {
    queue: async_channel::Sender<String>,
}

impl Accessibility {
    pub fn new() -> Self {
        let (queue, receiver) = async_channel::bounded(1);
        if std::env::var("NO_AT_BRIDGE").as_deref() != Ok("1") {
            let _ = std::thread::Builder::new()
                .name("at-spi".into())
                .spawn(move || {
                    let context = glib::MainContext::new();
                    let _ = context.with_thread_default(|| context.block_on(worker(receiver)));
                });
        }
        Self { queue }
    }

    pub fn announce(&self, text: String) {
        if !text.trim().is_empty() {
            // Keep only the latest selection during rapid keyboard navigation.
            let _ = self.queue.force_send(text);
        }
    }
}

#[derive(Default)]
struct Recent(Option<(String, Instant)>);

impl Recent {
    fn accept(&mut self, text: &str, now: Instant) -> bool {
        if self.0.as_ref().is_some_and(|(old, at)| {
            old == text && now.duration_since(*at) < Duration::from_millis(600)
        }) {
            return false;
        }
        self.0 = Some((text.to_owned(), now));
        true
    }
}

fn announcement(text: &str) -> Variant {
    // The variant carries the message. Detail 1 = ATSPI_LIVE_POLITE.
    (
        "",
        1i32,
        0i32,
        text.to_variant(),
        HashMap::<String, Variant>::new(),
    )
        .to_variant()
}

async fn worker(receiver: async_channel::Receiver<String>) {
    let mut bridge: Option<Bridge> = None;
    let mut retry = Instant::now();
    let mut recent = Recent::default();
    while let Ok(text) = receiver.recv().await {
        if bridge.as_ref().is_some_and(|b| b.bus.is_closed()) {
            bridge = None;
        }
        if bridge.is_none() {
            if Instant::now() < retry {
                continue;
            }
            let Ok(connected) = Bridge::connect().await else {
                retry = Instant::now() + Duration::from_secs(3);
                continue;
            };
            bridge = Some(connected);
        }
        // The desktop may turn off accessibility without dropping its bus.
        if let Some(session) = bridge.as_ref().and_then(|b| b.session.as_ref())
            && !enabled(session).await
        {
            bridge = None;
            retry = Instant::now() + Duration::from_secs(3);
            continue;
        }
        // Connection or registration may take longer than the selection lasts.
        if receiver.is_closed() {
            break;
        }
        let text = receiver.try_recv().unwrap_or(text);
        let text: String = text
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(512)
            .collect();
        if text.is_empty() || !recent.accept(&text, Instant::now()) {
            continue;
        }
        if let Some(b) = &bridge
            && b.emit(&text).is_err()
        {
            bridge = None;
        }
    }
}

async fn connect_bus(address: &str) -> Result<DBusConnection> {
    // Never launch a bus or open a remote transport.
    let address = address
        .split(';')
        .find(|s| s.starts_with("unix:"))
        .context("No local bus")?;
    let bus = DBusConnection::for_address_future(
        address,
        DBusConnectionFlags::AUTHENTICATION_CLIENT | DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
        None,
    )
    .await?;
    bus.set_exit_on_close(false);
    Ok(bus)
}

async fn enabled(session: &DBusConnection) -> bool {
    session
        .call_future(
            Some("org.a11y.Bus"),
            "/org/a11y/bus",
            "org.freedesktop.DBus.Properties",
            "Get",
            Some(&("org.a11y.Status", "IsEnabled").to_variant()),
            None,
            DBusCallFlags::NO_AUTO_START,
            700,
        )
        .await
        .ok()
        .and_then(|reply| reply.get::<(Variant,)>())
        .and_then(|v| v.0.get::<bool>())
        == Some(true)
}

async fn atspi_bus() -> Result<(DBusConnection, Option<DBusConnection>)> {
    if let Ok(address) = std::env::var("AT_SPI_BUS_ADDRESS") {
        return Ok((connect_bus(&address).await?, None));
    }
    let session = connect_bus(&std::env::var("DBUS_SESSION_BUS_ADDRESS")?).await?;
    ensure!(enabled(&session).await, "AT-SPI disabled");
    let address = session
        .call_future(
            Some("org.a11y.Bus"),
            "/org/a11y/bus",
            "org.a11y.Bus",
            "GetAddress",
            None,
            None,
            DBusCallFlags::NO_AUTO_START,
            700,
        )
        .await?;
    let (address,) = address
        .get::<(String,)>()
        .context("Missing accessibility bus")?;
    Ok((connect_bus(&address).await?, Some(session)))
}

type Reference = (String, ObjectPath);
fn reference(bus: &str, path: &str) -> Reference {
    (
        bus.into(),
        ObjectPath::try_from(path).expect("static AT-SPI path"),
    )
}

struct Bridge {
    bus: DBusConnection,
    session: Option<DBusConnection>,
    registrations: Vec<gio::RegistrationId>,
}

impl Drop for Bridge {
    fn drop(&mut self) {
        for id in self.registrations.drain(..) {
            let _ = self.bus.unregister_object(id);
        }
        // Closing this private connection also removes the registry entry.
        let _ = self.bus.close_sync(gio::Cancellable::NONE);
    }
}

struct Tree {
    app: Reference,
    window: Reference,
    desktop: RefCell<Reference>,
    id: Cell<i32>,
}

impl Tree {
    fn new(name: &str) -> Self {
        Self {
            app: reference(name, ROOT),
            window: reference(name, WINDOW),
            desktop: RefCell::new(reference(REGISTRY, ROOT)),
            id: Cell::new(-1),
        }
    }

    fn parent(&self, app: bool) -> Reference {
        if app {
            self.desktop.borrow().clone()
        } else {
            self.app.clone()
        }
    }

    fn property(&self, app: bool, key: &str) -> Variant {
        match key {
            "Name" => NAME.to_variant(),
            "Parent" => self.parent(app).to_variant(),
            "ChildCount" => i32::from(app).to_variant(),
            "Id" => self.id.get().to_variant(),
            "ToolkitName" => "GPUI".to_variant(),
            "AtspiVersion" => "2.1".to_variant(),
            _ => "".to_variant(),
        }
    }

    fn response(&self, app: bool, method: &str, args: &Variant) -> Variant {
        // AT-SPI application and frame roles. No synthetic focus events.
        let role = |root| if root { 75u32 } else { 23u32 };
        let interfaces = |root| {
            if root {
                vec![ACCESSIBLE, APPLICATION]
            } else {
                vec![ACCESSIBLE]
            }
        };
        // ENABLED, SHOWING, VISIBLE.
        let state = vec![(1u32 << 8) | (1 << 25) | (1 << 30), 0];
        match method {
            "GetApplication" => (&self.app,).to_variant(),
            "GetApplicationBusAddress" | "GetLocale" => ("",).to_variant(),
            "GetInterfaces" => (interfaces(app),).to_variant(),
            "GetAttributes" => (HashMap::<String, String>::new(),).to_variant(),
            "GetRelationSet" => (Vec::<(u32, Vec<Reference>)>::new(),).to_variant(),
            "GetRole" => (role(app),).to_variant(),
            "GetRoleName" | "GetLocalizedRoleName" => {
                (if app { "application" } else { "frame" },).to_variant()
            }
            "GetIndexInParent" => (if app { -1i32 } else { 0 },).to_variant(),
            "GetChildren" => {
                (app.then_some(&self.window).into_iter().collect::<Vec<_>>(),).to_variant()
            }
            "GetChildAtIndex" if app && args.get::<(i32,)>() == Some((0,)) => {
                (&self.window,).to_variant()
            }
            "GetChildAtIndex" => (reference("", "/org/a11y/atspi/null"),).to_variant(),
            "GetState" => (state,).to_variant(),
            "GetItems" => {
                let item = |root: bool| {
                    (
                        if root { &self.app } else { &self.window },
                        &self.app,
                        self.parent(root),
                        if root { -1i32 } else { 0 },
                        i32::from(root),
                        interfaces(root),
                        NAME,
                        role(root),
                        "",
                        &state,
                    )
                };
                (vec![item(true), item(false)],).to_variant()
            }
            _ => ().to_variant(),
        }
    }
}

impl Bridge {
    fn emit(&self, text: &str) -> Result<(), glib::Error> {
        self.bus.emit_signal(
            None,
            WINDOW,
            EVENT,
            "Announcement",
            Some(&announcement(text)),
        )
    }

    async fn connect() -> Result<Self> {
        let (bus, session) = atspi_bus().await?;
        let name = bus.unique_name().context("Missing bus name")?;
        let mut bridge = Self::attach(bus, name.as_str()).await?;
        bridge.session = session;
        Ok(bridge)
    }

    async fn attach(bus: DBusConnection, name: &str) -> Result<Self> {
        let tree = Rc::new(Tree::new(name));
        let mut bridge = Self {
            bus,
            session: None,
            registrations: Vec::new(),
        };
        let spec = DBusNodeInfo::for_xml(INTERFACES)?;
        for (path, iface) in [
            (ROOT, ACCESSIBLE),
            (WINDOW, ACCESSIBLE),
            (ROOT, APPLICATION),
            (CACHE, "org.a11y.atspi.Cache"),
        ] {
            let info = spec
                .lookup_interface(iface)
                .context("Unknown AT-SPI interface")?;
            let methods = tree.clone();
            let properties = tree.clone();
            let setter = tree.clone();
            let id = bridge
                .bus
                .register_object(path, &info)
                .method_call(move |_, _, path, _, method, args, invocation| {
                    invocation.return_value(Some(&methods.response(path == ROOT, method, &args)));
                })
                .property(move |_, _, path, _, key| properties.property(path == ROOT, key))
                .set_property(move |_, _, _, _, key, v| {
                    if key == "Id"
                        && let Some(id) = v.get::<i32>()
                    {
                        setter.id.set(id);
                        true
                    } else {
                        false
                    }
                })
                .build()?;
            bridge.registrations.push(id);
        }
        let reply = bridge
            .bus
            .call_future(
                Some(REGISTRY),
                ROOT,
                "org.a11y.atspi.Socket",
                "Embed",
                Some(&(&tree.app,).to_variant()),
                None,
                DBusCallFlags::NONE,
                1200,
            )
            .await?;
        let (desktop,) = reply
            .get::<(Reference,)>()
            .context("Missing AT-SPI desktop")?;
        tree.desktop.replace(desktop);
        Ok(bridge)
    }
}

const INTERFACES: &str = r#"<node>
<interface name="org.a11y.atspi.Application">
 <property name="Id" type="i" access="readwrite"/>
 <property name="ToolkitName" type="s" access="read"/>
 <property name="Version" type="s" access="read"/>
 <property name="AtspiVersion" type="s" access="read"/>
 <method name="GetApplicationBusAddress"><arg type="s" direction="out"/></method>
 <method name="GetLocale"><arg type="u" direction="in"/><arg type="s" direction="out"/></method>
</interface>
<interface name="org.a11y.atspi.Accessible">
 <property name="Name" type="s" access="read"/>
 <property name="Description" type="s" access="read"/>
 <property name="Parent" type="(so)" access="read"/>
 <property name="ChildCount" type="i" access="read"/>
 <property name="Locale" type="s" access="read"/>
 <property name="AccessibleId" type="s" access="read"/>
 <method name="GetApplication"><arg type="(so)" direction="out"/></method>
 <method name="GetInterfaces"><arg type="as" direction="out"/></method>
 <method name="GetAttributes"><arg type="a{ss}" direction="out"/></method>
 <method name="GetRelationSet"><arg type="a(ua(so))" direction="out"/></method>
 <method name="GetRole"><arg type="u" direction="out"/></method>
 <method name="GetRoleName"><arg type="s" direction="out"/></method>
 <method name="GetLocalizedRoleName"><arg type="s" direction="out"/></method>
 <method name="GetIndexInParent"><arg type="i" direction="out"/></method>
 <method name="GetChildAtIndex"><arg type="i" direction="in"/><arg type="(so)" direction="out"/></method>
 <method name="GetChildren"><arg type="a(so)" direction="out"/></method>
 <method name="GetState"><arg type="au" direction="out"/></method>
</interface>
<interface name="org.a11y.atspi.Cache">
 <method name="GetItems"><arg type="a((so)(so)(so)iiassusau)" direction="out"/></method>
</interface>
</node>"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_renders_are_quiet_and_recent_focus_is_retained() {
        let mut recent = Recent::default();
        let now = Instant::now();
        assert!(recent.accept("Play", now));
        assert!(!recent.accept("Play", now + Duration::from_millis(120)));
        assert!(recent.accept("Play", now + Duration::from_secs(1)));
        assert!(recent.accept("Edit", now + Duration::from_secs(1)));
        let (queue, rx) = async_channel::bounded(1);
        let bridge = Accessibility { queue };
        bridge.announce("old".into());
        bridge.announce("new".into());
        bridge.announce(" ".into());
        assert_eq!(rx.try_recv().unwrap(), "new");
        drop(rx);
        bridge.announce("no receiver".into());
    }

    #[test]
    fn unavailable_bus_is_a_recoverable_error() {
        let ctx = glib::MainContext::new();
        assert!(
            ctx.block_on(connect_bus("unix:path=/dev/null/no-a11y-bus"))
                .is_err()
        );
        assert!(ctx.block_on(connect_bus("tcp:host=localhost")).is_err());
    }

    // A private pair of GDBus peers tests the real wire protocol. No desktop
    // bus, Orca process or speech output is needed.
    #[test]
    fn registry_can_discover_the_window_and_receive_a_polite_announcement() -> Result<()> {
        let context = glib::MainContext::new();
        context.with_thread_default(|| context.block_on(check_protocol()))?
    }

    async fn check_protocol() -> Result<()> {
        use std::{os::unix::net::UnixStream, sync::mpsc};
        let (a, b) = UnixStream::pair()?;
        let peer = |stream: UnixStream| -> Result<DBusConnection> {
            let io = gio::SimpleIOStream::new(
                &gio::UnixInputStream::take_fd(stream.try_clone()?.into()),
                &gio::UnixOutputStream::take_fd(stream.into()),
            );
            Ok(DBusConnection::new_sync(
                &io,
                None,
                DBusConnectionFlags::NONE,
                None,
                gio::Cancellable::NONE,
            )?)
        };
        let registry = peer(a)?;
        let app = peer(b)?;
        let spec = DBusNodeInfo::for_xml(
            r#"<node><interface name="org.a11y.atspi.Socket">
                <method name="Embed"><arg type="(so)" direction="in"/><arg type="(so)" direction="out"/></method>
                </interface>
                <interface name="org.a11y.Status">
                    <property name="IsEnabled" type="b" access="read"/>
                </interface></node>"#,
        )?;
        let active = Rc::new(Cell::new(true));
        let state = active.clone();
        let status = registry
            .register_object(
                "/org/a11y/bus",
                &spec.lookup_interface("org.a11y.Status").unwrap(),
            )
            .property(move |_, _, _, _, _| state.get().to_variant())
            .build()?;
        assert!(enabled(&app).await);
        active.set(false);
        assert!(!enabled(&app).await);
        registry.unregister_object(status)?;
        let id = registry
            .register_object(
                ROOT,
                &spec.lookup_interface("org.a11y.atspi.Socket").unwrap(),
            )
            .method_call(|_, _, _, _, _, _, call| {
                call.return_value(Some(&(reference(":1.0", ROOT),).to_variant()))
            })
            .build()?;
        let bridge = Bridge::attach(app, ":1.1").await?;
        let children = registry
            .call_future(
                None,
                ROOT,
                ACCESSIBLE,
                "GetChildren",
                None,
                None,
                DBusCallFlags::NONE,
                500,
            )
            .await?;
        assert_eq!(
            children.get::<(Vec<Reference>,)>(),
            Some((vec![reference(":1.1", WINDOW)],))
        );
        let items = registry
            .call_future(
                None,
                CACHE,
                "org.a11y.atspi.Cache",
                "GetItems",
                None,
                None,
                DBusCallFlags::NONE,
                500,
            )
            .await?;
        assert_eq!(items.type_().as_str(), "(a((so)(so)(so)iiassusau))");
        assert_eq!(items.child_value(0).n_children(), 2);
        let (tx, rx) = mpsc::channel();
        let filter = registry.add_filter(move |_, msg, incoming| {
            if incoming
                && msg.path().as_deref() == Some(WINDOW)
                && msg.interface().as_deref() == Some(EVENT)
                && msg.member().as_deref() == Some("Announcement")
            {
                let _ = tx.send(msg.body());
            }
            Some(msg.clone())
        });
        let text = "Hades, Steam, selected, position 1 of 7";
        bridge.emit(text)?;
        let body = rx.recv_timeout(Duration::from_secs(2))?.unwrap();
        assert_eq!(body.type_().as_str(), "(siiva{sv})");
        assert_eq!(body.child_value(1).get::<i32>(), Some(1));
        assert_eq!(body.child_value(3).as_variant().unwrap().str(), Some(text));
        registry.remove_filter(filter);
        registry.unregister_object(id)?;
        Ok(())
    }
}
