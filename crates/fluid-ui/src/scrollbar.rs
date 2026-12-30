//! A vertical overlay scrollbar for a GPUI scroll container.

use gpui::{
    Bounds, CursorStyle, ElementId, HitboxBehavior, Hsla, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ScrollHandle, Styled, canvas, fill, point, px, size,
};
use std::cell::Cell;

#[derive(Clone, Copy)]
struct Track {
    top: f32,
    thumb: f32,
    travel: f32,
    extent: f32,
}

impl Track {
    fn new(y: f32, height: f32, extent: f32) -> Option<Self> {
        // Fractional display scaling can round otherwise fitting rows up by
        // a fraction of a logical pixel. Avoid painting a full-height thumb.
        if height <= 0. || extent < 1. {
            return None;
        }
        // Keep both a usable thumb and room to move it in short panes.
        let inset = 12_f32.min(height * 0.1);
        let length = height - 2. * inset;
        let thumb = (length * height / (height + extent))
            .clamp(24_f32.min(length / 2.), length - 4_f32.min(length / 2.));
        Some(Self {
            top: y + inset,
            thumb,
            travel: length - thumb,
            extent,
        })
    }

    fn thumb_top(self, offset: f32) -> f32 {
        self.top + self.travel * (-offset / self.extent).clamp(0., 1.)
    }

    // Save a fraction of the thumb so a resize during a drag preserves the grab point.
    fn grab(self, y: f32, offset: f32) -> f32 {
        let fraction = (y - self.thumb_top(offset)) / self.thumb;
        if (0. ..=1.).contains(&fraction) {
            fraction
        } else {
            0.5
        }
    }

    fn offset(self, y: f32, grab: f32) -> f32 {
        -self.extent * ((y - self.top - self.thumb * grab) / self.travel).clamp(0., 1.)
    }

    fn seek(self, handle: &ScrollHandle, y: f32, grab: f32) {
        handle.set_offset(point(handle.offset().x, px(self.offset(y, grab))));
    }
}

#[derive(Clone, Copy)]
struct Drag {
    grab: f32,
    started_active: bool,
}

/// Place after the tracked scroll container in the same relative parent. For a
/// uniform list, pass a clone of its `base_handle`. Give each scrollbar a stable,
/// distinct ID so simultaneous panes have independent drag state.
pub fn vertical_scrollbar(
    id: impl Into<ElementId>,
    handle: ScrollHandle,
    thumb_color: impl Into<Hsla>,
    active_color: impl Into<Hsla>,
) -> impl IntoElement {
    let id = id.into();
    let thumb_color = thumb_color.into();
    let active_color = active_color.into();
    canvas(
        move |bounds, window, cx| {
            let width = bounds.size.width.min(px(14.));
            if width <= px(0.) {
                return None;
            }
            let track = Track::new(
                bounds.top().into(),
                bounds.size.height.into(),
                handle.max_offset().height.into(),
            )?;
            let area = Bounds::new(
                point(bounds.right() - width, bounds.top()),
                size(width, bounds.size.height),
            );
            let hitbox = window.insert_hitbox(area, HitboxBehavior::BlockMouseExceptScroll);
            let drag = window.use_keyed_state(id, cx, |_, _| Cell::new(None::<Drag>));
            Some((track, hitbox, drag, handle))
        },
        move |_, state, window, cx| {
            let Some((track, hitbox, drag, handle)) = state else {
                return;
            };
            let hovered = hitbox.is_hovered(window);
            let state = drag.read(cx);
            if !window.is_window_active() && state.get().is_some_and(|d| d.started_active) {
                state.set(None);
            }
            let dragging = state.get().is_some();
            if dragging {
                window.set_window_cursor_style(CursorStyle::ClosedHand);
            } else {
                window.set_cursor_style(CursorStyle::OpenHand, &hitbox);
            }
            let (width, color) = if hovered || dragging {
                (px(7.), active_color)
            } else {
                (px(4.), thumb_color)
            };
            let width = width.min(hitbox.size.width);
            let x = hitbox.left() + (hitbox.size.width - width) * 0.5;
            let top = track.thumb_top(handle.offset().y.into());
            let rect = Bounds::new(point(x, px(top)), size(width, px(track.thumb)));
            window.paint_quad(fill(rect, color).corner_radii(width.min(px(track.thumb)) * 0.5));

            let view = window.current_view();
            let hit = hitbox.id;
            window.on_mouse_event({
                let handle = handle.clone();
                let drag = drag.clone();
                move |event: &MouseDownEvent, phase, window, cx| {
                    if !phase.capture() || event.button != MouseButton::Left {
                        return;
                    }
                    if !hit.is_hovered(window) {
                        if drag.read(cx).take().is_some() {
                            cx.notify(view);
                        }
                        return;
                    }
                    let y = event.position.y.into();
                    let grab = track.grab(y, handle.offset().y.into());
                    drag.read(cx).set(Some(Drag {
                        grab,
                        started_active: window.is_window_active(),
                    }));
                    track.seek(&handle, y, grab);
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify(view);
                }
            });
            // Only the initial press requires a hit. Capture moves and releases
            // anywhere in the window before a row or button can handle them.
            window.on_mouse_event({
                let handle = handle.clone();
                let drag = drag.clone();
                move |event: &MouseMoveEvent, phase, window, cx| {
                    if !phase.capture() {
                        return;
                    }
                    if let Some(d) = drag.read(cx).get() {
                        if event.dragging() {
                            track.seek(&handle, event.position.y.into(), d.grab);
                            cx.stop_propagation();
                        } else {
                            // The button may have been released outside the window.
                            drag.read(cx).set(None);
                        }
                        cx.notify(view);
                    } else if hovered != hit.is_hovered(window) {
                        cx.notify(view);
                    }
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                if phase.capture()
                    && event.button == MouseButton::Left
                    && let Some(d) = drag.read(cx).take()
                {
                    track.seek(&handle, event.position.y.into(), d.grab);
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify(view);
                }
            });
        },
    )
    .absolute()
    .inset_0()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_track_when_content_fits() {
        assert!(Track::new(0., 100., 0.).is_none());
        assert!(Track::new(0., 0., 50.).is_none());
    }

    #[test]
    fn fractional_rounding_does_not_create_a_scrollbar() {
        // Two 287 px rows round to 431 device pixels each at 1.5×.
        let extent = 2. * 431. / 1.5 - 574.;
        assert!(Track::new(0., 574., extent).is_none());
        assert!(Track::new(0., 574., 0.99).is_none());
        assert!(Track::new(0., 574., 1.).is_some());
    }

    #[test]
    fn grabbing_the_thumb_does_not_jump_and_dragging_past_the_ends_clamps() {
        let track = Track::new(130., 600., 1200.).unwrap();
        for offset in [0., -400., -1200.] {
            let y = track.thumb_top(offset) + 3.;
            let grab = track.grab(y, offset);
            assert!((track.offset(y, grab) - offset).abs() < 0.001);
            assert_eq!(track.offset(-10., grab), 0.);
            assert_eq!(track.offset(1000., grab), -1200.);
        }
    }

    #[test]
    fn clicking_track_centers_thumb_and_preserves_horizontal_offset() {
        let handle = ScrollHandle::new();
        handle.set_offset(point(px(-10.), px(0.)));
        let track = Track::new(40., 400., 800.).unwrap();
        let grab = track.grab(240., 0.);
        assert_eq!(grab, 0.5);
        track.seek(&handle, 240., grab);
        assert_eq!(handle.offset(), point(px(-10.), px(-400.)));
    }

    #[test]
    fn short_viewports_and_nearly_fitting_content_retain_travel() {
        for height in [1., 19., 40., 72., 1080.] {
            for extent in [1., 400., 100_000.] {
                let track = Track::new(0., height, extent).unwrap();
                assert!(track.travel > 0. && track.thumb > 0.);
                assert!(track.thumb_top(-extent) + track.thumb <= height);
                assert_eq!(track.offset(0., 0.5), 0.);
                assert_eq!(track.offset(height, 0.5), -extent);
            }
        }
    }
}
