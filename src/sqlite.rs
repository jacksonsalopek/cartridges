//! Narrow SQLite boundary for the launcher and local metadata readers.
//! SQL is supplied by the application. Bind all external values as parameters.
//! A statement is private, valid only for the duration of one query, and cannot
//! escape the borrow of its connection or bound values.
use anyhow::{Context, Result, bail, ensure};
use std::{
    ffi::{CString, c_char, c_int, c_void},
    fs,
    os::unix::{
        ffi::OsStrExt,
        fs::{FileExt, MetadataExt},
    },
    path::{Path, PathBuf},
    ptr, slice, str,
    sync::atomic::{AtomicBool, Ordering},
};

pub type Rows = Vec<Vec<Option<String>>>;

type Handle = *mut c_void;
#[link(name = "sqlite3")]
unsafe extern "C" {
    fn sqlite3_open_v2(
        name: *const c_char,
        db: *mut Handle,
        flags: c_int,
        vfs: *const c_char,
    ) -> c_int;
    fn sqlite3_close_v2(db: Handle) -> c_int;
    fn sqlite3_extended_errcode(db: Handle) -> c_int;
    fn sqlite3_busy_timeout(db: Handle, ms: c_int) -> c_int;
    fn sqlite3_limit(db: Handle, id: c_int, value: c_int) -> c_int;
    fn sqlite3_prepare_v2(
        db: Handle,
        sql: *const c_char,
        bytes: c_int,
        stmt: *mut Handle,
        tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_stmt_readonly(stmt: Handle) -> c_int;
    fn sqlite3_bind_parameter_count(stmt: Handle) -> c_int;
    fn sqlite3_bind_text(
        stmt: Handle,
        index: c_int,
        value: *const c_char,
        bytes: c_int,
        destructor: Option<unsafe extern "C" fn(Handle)>,
    ) -> c_int;
    fn sqlite3_progress_handler(
        db: Handle,
        interval: c_int,
        callback: Option<unsafe extern "C" fn(Handle) -> c_int>,
        context: Handle,
    );
    fn sqlite3_step(stmt: Handle) -> c_int;
    fn sqlite3_column_count(stmt: Handle) -> c_int;
    fn sqlite3_column_type(stmt: Handle, index: c_int) -> c_int;
    fn sqlite3_column_text(stmt: Handle, index: c_int) -> *const u8;
    fn sqlite3_column_bytes(stmt: Handle, index: c_int) -> c_int;
    fn sqlite3_finalize(stmt: Handle) -> c_int;
}

const READ_ONLY: c_int = 1;
const READ_WRITE_CREATE: c_int = 2 | 4;
const PRIVATE_CACHE: c_int = 0x0004_0000;
const FULL_MUTEX: c_int = 0x0001_0000;
const LIMIT_LENGTH: c_int = 0;
const NULL: c_int = 5;
const ROW: c_int = 100;
const DONE: c_int = 101;

pub struct Db {
    raw: Handle,
    read_only: bool,
    // Keep this alive until sqlite3_close_v2 has released any WAL handles.
    snapshot: Option<WalCopy>,
}

// Even a read-only connection to a database in WAL mode can create or
// update -wal and -shm files. Give SQLite a private copy in that case.
// Include committed frames still in the journal. Never copy shared memory,
// nor ignore a live journal by telling SQLite that its source is immutable.
struct WalCopy(PathBuf);
impl Drop for WalCopy {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(PartialEq)]
struct Stamp {
    ino: u64,
    size: u64,
    ctime: (i64, i64),
}
impl Stamp {
    fn read(path: &Path) -> Result<Option<Self>> {
        let info = match path.symlink_metadata() {
            Ok(info) => info,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        ensure!(info.is_file(), "Invalid database file");
        Ok(Some(Self {
            ino: info.ino(),
            size: info.len(),
            ctime: (info.ctime(), info.ctime_nsec()),
        }))
    }
}

impl WalCopy {
    fn copy(path: &Path) -> Result<Self> {
        let sidecar = |suffix: &str| {
            let mut name = path.as_os_str().to_os_string();
            name.push(suffix);
            PathBuf::from(name)
        };
        let wal = sidecar("-wal");
        let journal = sidecar("-journal");
        let stamp = || -> Result<_> {
            ensure!(
                !journal.try_exists()?,
                "Source journal busy. Retry the scan"
            );
            Ok((
                Stamp::read(path)?.context("Source unavailable")?,
                Stamp::read(&wal)?,
            ))
        };
        let before = stamp()?;
        ensure!(
            before
                .0
                .size
                .saturating_add(before.1.as_ref().map_or(0, |s| s.size))
                <= 1024 * 1024 * 1024,
            "Source database is too large"
        );
        let dir = glib::mkdtemp(std::env::temp_dir().join("cartridges-scan-XXXXXX"))
            .context("Cannot create private scan directory")?;
        let copy = Self(dir);
        let copy_file = |src: &Path, name: &str, len: u64| -> Result<()> {
            use std::io::Read;
            let mut input = fs::File::open(src)?.take(len);
            let mut output = fs::File::create_new(copy.0.join(name))?;
            ensure!(
                std::io::copy(&mut input, &mut output)? == len,
                "Source changed. Retry the scan"
            );
            Ok(())
        };
        copy_file(path, "db", before.0.size)?;
        if let Some(info) = &before.1 {
            copy_file(&wal, "db-wal", info.size)?;
        }
        ensure!(stamp()? == before, "Source changed. Retry the scan");
        Ok(copy)
    }
}

// SAFETY: SQLite's serialized mode and exclusive Rust ownership permit moving
// the connection to a worker. It is not Sync. No statement outlives a query.
unsafe impl Send for Db {}

struct Statement(Handle);
impl Drop for Statement {
    fn drop(&mut self) {
        // SAFETY: this guard owns the sole statement returned by prepare_v2.
        unsafe { sqlite3_finalize(self.0) };
    }
}
impl Drop for Db {
    fn drop(&mut self) {
        // SAFETY: open_v2 returned this handle and all statements are gone.
        unsafe { sqlite3_close_v2(self.raw) };
    }
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        Self::connect(path, false)
    }

    /// Never create a missing source database or write through this connection.
    pub fn read_only(path: &Path) -> Result<Self> {
        ensure!(path.is_file(), "Source database unavailable");
        let path = path.canonicalize()?;
        let mut mode = [0u8; 2];
        fs::File::open(&path)?.read_exact_at(&mut mode, 18)?;
        // SQLite file format header bytes 18 and 19 are the write/read
        // versions. Version 2 denotes WAL, including when no client is open.
        if mode.contains(&2) {
            let copy = WalCopy::copy(&path)?;
            let mut db = Self::connect(&copy.0.join("db"), true)?;
            db.snapshot = Some(copy);
            Ok(db)
        } else {
            Self::connect(&path, true)
        }
    }

    fn connect(path: &Path, read_only: bool) -> Result<Self> {
        let name = CString::new(path.as_os_str().as_bytes())?;
        let mode = if read_only {
            READ_ONLY
        } else {
            READ_WRITE_CREATE
        };
        let mut raw = ptr::null_mut();
        // SAFETY: name is terminated, raw is writable, and null selects the default VFS.
        let code = unsafe {
            sqlite3_open_v2(
                name.as_ptr(),
                &mut raw,
                mode | FULL_MUTEX | PRIVATE_CACHE,
                ptr::null(),
            )
        };
        ensure!(!raw.is_null(), "Cannot allocate database connection");
        let db = Self {
            raw,
            read_only,
            snapshot: None,
        };
        db.check(code)?;
        // SAFETY: raw is open and exclusively owned.
        unsafe {
            db.check(sqlite3_busy_timeout(raw, 2000))?;
            sqlite3_limit(raw, LIMIT_LENGTH, 16 * 1024 * 1024);
        }
        db.query("PRAGMA trusted_schema = OFF", &[])?;
        db.query("PRAGMA foreign_keys = ON", &[])?;
        if read_only {
            db.query("PRAGMA query_only = ON", &[])?;
        }
        Ok(db)
    }

    fn check(&self, code: c_int) -> Result<()> {
        if code != 0 {
            // Never include SQL, bound data, or filenames in diagnostic output.
            // SAFETY: self owns a live database handle.
            let detail = unsafe { sqlite3_extended_errcode(self.raw) };
            bail!("SQLite operation failed (code {detail})")
        }
        Ok(())
    }

    /// Stop long-running SQLite statements even before their first row.
    pub fn query_cancellable(
        &self,
        sql: &str,
        params: &[&str],
        cancel: &AtomicBool,
    ) -> Result<Rows> {
        unsafe extern "C" fn poll(ctx: Handle) -> c_int {
            // SAFETY: Guard unregisters this callback before the shared
            // AtomicBool is released. It is installed only for this query.
            i32::from(unsafe { &*ctx.cast::<AtomicBool>() }.load(Ordering::Relaxed))
        }
        struct Guard(Handle);
        impl Drop for Guard {
            fn drop(&mut self) {
                // SAFETY: The anonymous guard drops before the borrow of Db ends.
                unsafe { sqlite3_progress_handler(self.0, 0, None, ptr::null_mut()) };
            }
        }
        ensure!(!cancel.load(Ordering::Relaxed), "Scan cancelled");
        // SAFETY: Db is !Sync and query invokes no application code. The
        // pointer points to a live atomic, never written by SQLite.
        unsafe {
            sqlite3_progress_handler(
                self.raw,
                1000,
                Some(poll),
                ptr::from_ref(cancel).cast_mut().cast(),
            )
        };
        let _guard = Guard(self.raw);
        self.query(sql, params)
    }

    pub fn query(&self, sql: &str, params: &[&str]) -> Result<Rows> {
        let sql = CString::new(sql)?;
        let mut raw = ptr::null_mut();
        // SAFETY: the statement and input remain alive for this scope. SQLite
        // sets raw to null on error or empty input. The guard finalizes it on
        // every exit before any borrowed text parameters can be dropped.
        unsafe {
            self.check(sqlite3_prepare_v2(
                self.raw,
                sql.as_ptr(),
                -1,
                &mut raw,
                ptr::null_mut(),
            ))?;
            ensure!(!raw.is_null(), "Missing statement");
            let _guard = Statement(raw);
            ensure!(
                !self.read_only || sqlite3_stmt_readonly(raw) != 0,
                "Read-only source"
            );
            ensure!(
                params.len() == sqlite3_bind_parameter_count(raw) as usize,
                "Wrong parameter count"
            );
            for (i, value) in params.iter().enumerate() {
                // None means SQLITE_STATIC. bytes is checked, and does not
                // require a NUL terminator. SQLite bind indexes start at 1.
                self.check(sqlite3_bind_text(
                    raw,
                    (i + 1).try_into()?,
                    value.as_ptr().cast(),
                    value.len().try_into()?,
                    None,
                ))?;
            }
            let mut rows = Vec::new();
            let mut budget = 256usize * 1024 * 1024;
            loop {
                match sqlite3_step(raw) {
                    ROW => {
                        let mut row = Vec::new();
                        for col in 0..sqlite3_column_count(raw) {
                            let value = if sqlite3_column_type(raw, col) == NULL {
                                None
                            } else {
                                let data = sqlite3_column_text(raw, col);
                                let len = usize::try_from(sqlite3_column_bytes(raw, col))?;
                                ensure!(!data.is_null(), "Cannot read database column");
                                // SQLite guarantees this range until the next
                                // step, conversion or finalize. Copy it now.
                                Some(str::from_utf8(slice::from_raw_parts(data, len))?.to_owned())
                            };
                            let cost = 64 + value.as_ref().map_or(0, String::len);
                            ensure!(cost <= budget, "Query result exceeds memory budget");
                            budget -= cost;
                            row.push(value);
                        }
                        rows.push(row);
                    }
                    DONE => return Ok(rows),
                    code => self.check(code)?,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binds_text_without_interpolation_and_preserves_nulls() -> Result<()> {
        let db = Db::open(Path::new(":memory:"))?;
        let unusual = "'; DROP TABLE games; --\0丸";
        let rows = db.query("SELECT ?,NULL,?,7", &[unusual, ""])?;
        assert_eq!(
            rows[0],
            [
                Some(unusual.into()),
                None,
                Some("".into()),
                Some("7".into())
            ]
        );
        assert!(db.query("SELECT ?", &[]).is_err());
        Ok(())
    }

    #[test]
    fn source_is_read_only() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("library");
        assert!(Db::read_only(&file).is_err());
        Db::open(&file)?.query("CREATE TABLE example(name TEXT)", &[])?;
        let source = Db::read_only(&file)?;
        assert_eq!(
            source.query("PRAGMA foreign_keys", &[])?[0][0].as_deref(),
            Some("1")
        );
        assert_eq!(
            source.query("PRAGMA table_info(example)", &[])?[0][1].as_deref(),
            Some("name")
        );
        assert!(source.query("DELETE FROM example", &[]).is_err());
        Ok(())
    }
}
