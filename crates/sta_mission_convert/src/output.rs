//! Where the command line writes and what it deletes (LUA-15f).
//!
//! An [`OutDir`] is the output folder: `<out>/missions/<stem>.lua`, and a manifest
//! `<out>/.sta_mission_convert.manifest` of the files this tool wrote (a SHA-256 of the content
//! and the name). The rules, all checked on resolved paths (see [`crate::paths`]):
//!
//! - the tool deletes **only** files the manifest lists, only while they are still regular files
//!   inside `<out>/missions` with exactly the content it wrote (a changed file is the player's:
//!   foreign); a full run deletes those before it converts, so a killed full run loses the earlier
//!   set;
//! - it refuses an output folder that holds `.lua` files in `missions/` that it did not write (or
//!   that changed since), unless `--keep-foreign` says to go on and leave them alone; a file it
//!   would have to overwrite that is foreign is a failed mission, never overwritten; a `.lua` file
//!   whose first line is the Python tool's header (`-- <mission>: converted by tools/<x>_to_lua.py
//!   (LUA-nn) from ...`) is an earlier conversion by the Python wrapper: no hash says whether the
//!   player edited it, so it is **not deleted** but renamed in place to `<name>.old` (`.old2`, ...;
//!   a name that is never a mission script and never overwrites anything), by a full run, or by a
//!   write that would replace it;
//! - it refuses a symbolic link as the output folder, as `missions/`, as the manifest or as a file
//!   it would replace or delete (such a file is not ours);
//! - every write goes through [`OutDir::write`], which re-checks the folder right before it,
//!   writes a temporary file in the same folder (created exclusively) and renames it into place, so
//!   an interrupted run leaves no half file under a name the game or the manifest trusts;
//! - the manifest is updated before the file is renamed (the old and the new hash are both listed
//!   until the run ends), so a file written by a killed run is still recognised as ours.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// The manifest's file name, in the output folder.
pub const MANIFEST: &str = ".sta_mission_convert.manifest";
/// How many aside names (`.old`, `.old2`, ...) are tried for one file.
pub const MAX_ASIDE: usize = 99;
const MANIFEST_HEAD: &str = "sta_mission_convert-manifest 1";

fn sha_hex(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

fn is_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `.<safe name>.tmp-<pid>-<n>`: the name of a temporary file this tool makes ([`OutDir::atomic`]).
fn is_own_temp(n: &str) -> bool {
    let Some(rest) = n.strip_prefix('.') else { return false };
    let Some((name, tail)) = rest.rsplit_once(".tmp-") else { return false };
    let mut nums = tail.split('-');
    let digits = |x: Option<&str>| x.is_some_and(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit()));
    safe_name(name) && digits(nums.next()) && digits(nums.next()) && nums.next().is_none()
}

/// Removes the temporary files of this tool's own naming ([`is_own_temp`]) in `dir` that are over
/// an hour old (a run that is still writing has a younger one): regular files only.
///
/// `only` limits it to the temporary files of that one file name (the output folder's root is
/// wherever the caller points, so only the manifest's own temporary names may go there).
fn remove_old_temps(dir: &Path, only: Option<&str>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let wanted = only.is_none_or(|o| n.strip_prefix('.').and_then(|r| r.rsplit_once(".tmp-")).is_some_and(|(name, _)| name == o));
        if wanted
            && is_own_temp(&n)
            && e.file_type().is_ok_and(|t| t.is_file())
            && e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 3600)
        {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// Whether `bytes` start with the header line the Python converters write:
/// `-- <mission>: converted by tools/<x>_to_lua.py (LUA-nn) from <file>...`.
fn python_header(bytes: &[u8]) -> bool {
    let end = bytes.iter().take(2048).position(|&b| b == b'\n').unwrap_or(bytes.len().min(2048));
    let line = String::from_utf8_lossy(&bytes[..end]);
    line.starts_with("-- ")
        && line.contains(": converted by tools/")
        && line.contains("_to_lua.py (LUA-")
        && line.contains(") from ")
}

/// Why a file could not be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteError {
    /// The target exists and is not this tool's: that mission fails, the run goes on.
    Collision(String),
    /// The target is a file this tool wrote that the player has edited since, and the folder was
    /// opened with [`Edited::Keep`]: the file stays as it is, the run goes on.
    Kept,
    /// Anything else: the run stops.
    Fatal(String),
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Collision(m) | Self::Fatal(m) => f.write_str(m),
            Self::Kept => f.write_str("the file was edited since the tool wrote it: kept"),
        }
    }
}

/// What the folder does with a file the tool wrote (the manifest lists its name) whose content
/// has changed since: the player edited it. A file the manifest does not list is foreign whatever
/// the policy says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Edited {
    /// The command line's rule: an edited file is a foreign one (the folder is refused, or with
    /// `--keep-foreign` the file is left and a mission that would overwrite it fails).
    #[default]
    Foreign,
    /// The game's normal run: an edited file is kept as it is, stays listed in the manifest and is
    /// reported ([`WriteError::Kept`]); everything else is replaced as usual.
    Keep,
    /// The game's explicit "replace edited scripts": an edited file is renamed to `<name>.old`
    /// (`.old2`, ...; never overwriting, never deleted) and the run writes its own in its place, as
    /// for a file of the Python tool. A run that stops before it has written the new file loses
    /// nothing.
    Replace,
}

impl From<String> for WriteError {
    fn from(m: String) -> Self {
        Self::Fatal(m)
    }
}

/// A file name the tool may create: one component, no separators, no drive or stream syntax.
fn safe_name(n: &str) -> bool {
    !n.is_empty()
        && n != "."
        && n != ".."
        && !n.contains(['/', '\\', ':', '\0'])
        && n.len() <= 200
}

/// The output folder with its manifest.
#[derive(Debug)]
pub struct OutDir {
    /// The resolved folder.
    root: PathBuf,
    /// `(hash, name)` of the files the tool wrote: `name` is a file in `missions/`.
    manifest: Vec<(String, String)>,
    keep_foreign: bool,
    /// Files of the Python tool moved aside in this run, `(old name, new name)`.
    moved: Vec<(String, String)>,
    /// Those of `moved` that were the player's edits (not told yet).
    moved_edits: Vec<(String, String)>,
    edited: Edited,
}

impl OutDir {
    fn missions(&self) -> PathBuf {
        self.root.join("missions")
    }

    fn manifest_path(&self) -> PathBuf {
        self.root.join(MANIFEST)
    }

    /// Looks at the folder (`root` resolved, `given` as the user wrote it) and refuses what the
    /// rules above refuse. Writes and deletes nothing.
    ///
    /// `root` must be the resolved folder ([`crate::paths::resolve`]): the caller's checks (not
    /// inside an install, a game folder or the checkout) were made on that form, and every write
    /// re-resolves it to notice a folder swapped underneath. A `root` that is not its own resolved
    /// form is refused here, with a message that says so, instead of at the first write and only
    /// on the systems where the two forms differ (a temp folder behind a link, another canonical
    /// form of the same path).
    pub fn inspect(given: &Path, root: PathBuf, keep_foreign: bool) -> Result<OutDir, String> {
        Self::inspect_with(given, root, keep_foreign, Edited::Foreign)
    }

    /// [`OutDir::inspect`] with a policy for the files the player edited ([`Edited`]).
    pub fn inspect_with(given: &Path, root: PathBuf, keep_foreign: bool, edited: Edited) -> Result<OutDir, String> {
        let shown = given.display();
        if let Ok(abs) = std::path::absolute(given)
            && fs::symlink_metadata(&abs).is_ok_and(|m| m.file_type().is_symlink())
        {
            return Err(format!("output folder {shown} is a symbolic link: the tool does not write through links"));
        }
        let resolved = crate::paths::resolve(&root)?;
        if resolved != root {
            return Err(format!(
                "output folder {shown}: {} is not its resolved form ({}); the caller must pass the resolved folder",
                root.display(),
                resolved.display()
            ));
        }
        let mut me = OutDir { root, manifest: Vec::new(), keep_foreign, moved: Vec::new(), moved_edits: Vec::new(), edited };
        match fs::symlink_metadata(&me.root) {
            Ok(m) if !m.is_dir() => return Err(format!("output folder {shown} exists and is not a folder")),
            Ok(_) => {}
            Err(_) => return Ok(me),
        }
        me.read_manifest(&shown.to_string())?;
        let mdir = me.missions();
        match fs::symlink_metadata(&mdir) {
            Ok(m) if m.file_type().is_symlink() || !m.is_dir() => {
                return Err(format!("{}/missions is a symbolic link or not a folder: refused", shown));
            }
            Ok(_) => {}
            Err(_) => return Ok(me),
        }
        let foreign = me.foreign_files()?;
        if !foreign.is_empty() && !keep_foreign {
            return Err(format!(
                "output folder {shown} holds {} .lua file(s) in missions/ that this tool did not write (or that changed \
                 since it wrote them); it will not delete them. Use another folder, remove them yourself, or pass \
                 --keep-foreign to convert into this folder and leave them untouched (a mission whose file would \
                 collide with one of them is then an error)",
                foreign.len()
            ));
        }
        Ok(me)
    }

    fn read_manifest(&mut self, shown: &str) -> Result<(), String> {
        let p = self.manifest_path();
        match fs::symlink_metadata(&p) {
            Err(_) => return Ok(()),
            Ok(m) if m.file_type().is_symlink() || !m.is_file() => {
                return Err(format!("{shown}/{MANIFEST} is a symbolic link or not a file: refused"));
            }
            Ok(_) => {}
        }
        let text = fs::read(&p).map_err(|e| format!("{shown}/{MANIFEST}: {e}"))?;
        let text = String::from_utf8_lossy(&text).replace('\r', "");
        let bad = || {
            format!(
                "{shown}/{MANIFEST} is damaged: the tool cannot tell which files it wrote. Remove the folder's \
                 missions/ files and the manifest yourself, or use another folder"
            )
        };
        let mut lines = text.lines();
        if lines.next() != Some(MANIFEST_HEAD) {
            return Err(bad());
        }
        for l in lines {
            let (h, n) = l.split_once("  ").ok_or_else(bad)?;
            if !is_hash(h) || !safe_name(n) {
                return Err(bad());
            }
            self.manifest.push((h.to_owned(), n.to_owned()));
        }
        Ok(())
    }

    /// Whether the regular file `name` in `missions/` has the content the manifest lists for it.
    fn matches_manifest(&self, name: &str, path: &Path) -> bool {
        let Ok(m) = fs::symlink_metadata(path) else { return false };
        if !m.is_file() {
            return false;
        }
        let Ok(bytes) = fs::read(path) else { return false };
        let h = sha_hex(&bytes);
        self.manifest.iter().any(|(mh, mn)| *mh == h && mn == name)
    }

    /// Whether the regular file `name` is one the tool wrote (its name is listed) whose content is
    /// no longer what the manifest lists: the player edited it.
    fn is_edited(&self, name: &str, path: &Path) -> bool {
        self.manifest.iter().any(|(_, mn)| mn == name)
            && fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
            && !self.matches_manifest(name, path)
    }

    /// Whether the file is the tool's to delete or replace: it has the content it wrote. (An edited
    /// file is never deleted; under [`Edited::Replace`] it is moved aside.)
    fn is_ours(&self, name: &str, path: &Path) -> bool {
        self.matches_manifest(name, path)
    }

    /// Whether the regular file `name` of `missions/` is there and is either what the tool wrote or
    /// an edit of it (a run keeps both; the stamp counts both as present).
    pub fn holds(&self, name: &str) -> bool {
        let p = self.missions().join(name);
        self.matches_manifest(name, &p) || self.is_edited(name, &p)
    }

    /// The `.lua` files of `missions/` the tool wrote that the player has edited since, sorted
    /// (file names).
    pub fn edited_names(&self) -> Vec<String> {
        let Ok(rd) = fs::read_dir(self.missions()) else { return Vec::new() };
        let mut v: Vec<String> = rd
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.to_lowercase().ends_with(".lua") && self.is_edited(n, &self.missions().join(n)))
            .collect();
        v.sort();
        v
    }

    /// Whether `path` is a regular file whose first line is the Python tool's header: an earlier
    /// conversion by it (maybe edited since: there is no hash to tell), moved aside, never deleted.
    fn is_python_output(&self, path: &Path) -> bool {
        let Ok(m) = fs::symlink_metadata(path) else { return false };
        if !m.is_file() {
            return false;
        }
        fs::read(path).is_ok_and(|b| python_header(&b))
    }

    /// Renames `missions/<name>` to a name the tool never writes and the game never lists
    /// (`<name>.old`, `<name>.old2`, ... up to [`MAX_ASIDE`]): nothing is overwritten. Only a name
    /// that exists is skipped; any other error, or no free name, is an error with a clear text.
    /// Answers with the new name.
    fn move_aside(&mut self, name: &str) -> Result<String, String> {
        let mdir = self.missions();
        for k in 1..=MAX_ASIDE {
            let new = if k == 1 { format!("{name}.old") } else { format!("{name}.old{k}") };
            let dest = mdir.join(&new);
            if fs::symlink_metadata(&dest).is_ok() {
                continue;
            }
            // reserve the name exclusively, then rename over our own empty reservation
            match fs::OpenOptions::new().write(true).create_new(true).open(&dest) {
                Ok(_) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => {
                    return Err(format!("cannot move {} aside ({}: {e})", mdir.join(name).display(), dest.display()));
                }
            }
            if let Err(m) = self.check() {
                let _ = fs::remove_file(&dest);
                return Err(m);
            }
            if let Err(e) = fs::rename(mdir.join(name), &dest) {
                let _ = fs::remove_file(&dest);
                return Err(format!("cannot move {} aside: {e}", mdir.join(name).display()));
            }
            self.moved.push((name.to_owned(), new.clone()));
            return Ok(new);
        }
        Err(format!(
            "cannot move {} aside: the names {name}.old to {name}.old{MAX_ASIDE} are all taken",
            mdir.join(name).display()
        ))
    }

    /// [`Self::move_aside`] for a script the player edited.
    fn move_edit_aside(&mut self, name: &str) -> Result<(), String> {
        let new = self.move_aside(name)?;
        self.moved_edits.push((name.to_owned(), new));
        Ok(())
    }

    /// The scripts the player edited that were moved aside since the last call: `(old name, new name)`. They are in
    /// [`Self::take_moved`] too.
    pub fn take_moved_edits(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.moved_edits)
    }

    /// The files moved aside since the last call: `(old name, new name)`.
    pub fn take_moved(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.moved)
    }

    /// How many of the files in `missions/` are this tool's (what a summary may count).
    pub fn count_ours(&self) -> usize {
        let Ok(rd) = fs::read_dir(self.missions()) else { return 0 };
        rd.flatten()
            .filter(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                n.ends_with(".lua") && self.is_ours(&n, &e.path())
            })
            .count()
    }

    /// The `.lua` entries of `missions/` that are not ours (links and folders included).
    fn foreign_files(&self) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        let rd = fs::read_dir(self.missions()).map_err(|e| format!("{}: {e}", self.missions().display()))?;
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            // an edit is kept (Keep) or moved aside (Replace): neither is foreign
            let kept = self.edited != Edited::Foreign && self.is_edited(&n, &e.path());
            if n.to_lowercase().ends_with(".lua") && !self.is_ours(&n, &e.path()) && !self.is_python_output(&e.path()) && !kept {
                out.push(n);
            }
        }
        out.sort();
        Ok(out)
    }

    /// Re-checks that the folder is still the resolved one with no link in the way, right before
    /// a write or a delete.
    fn check(&self) -> Result<(), String> {
        let again = crate::paths::resolve(&self.root)?;
        if again != self.root {
            return Err(format!("output folder {} changed while the tool ran: refused", self.root.display()));
        }
        if let Ok(m) = fs::symlink_metadata(self.missions())
            && (m.file_type().is_symlink() || !m.is_dir())
        {
            return Err(format!("{}/missions is a symbolic link or not a folder: refused", self.root.display()));
        }
        Ok(())
    }

    fn save_manifest(&self) -> Result<(), String> {
        let mut lines: Vec<String> = self.manifest.iter().map(|(h, n)| format!("{h}  {n}")).collect();
        lines.sort();
        lines.dedup();
        let text = format!("{MANIFEST_HEAD}\n{}\n", lines.join("\n")).replace("\n\n", "\n");
        self.atomic(&self.manifest_path(), text.as_bytes()).map_err(|e| format!("{}: {e}", self.manifest_path().display()))
    }

    /// Writes `bytes` to `target` through a temporary file in its folder and a rename.
    fn atomic(&self, target: &Path, bytes: &[u8]) -> io::Result<()> {
        use std::io::Write;
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = target.parent().expect("a target has a folder");
        let name = target.file_name().expect("a target has a name").to_string_lossy().into_owned();
        let tmp = dir.join(format!(
            ".{name}.tmp-{}-{}",
            std::process::id(),
            N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        let r = f.write_all(bytes).and_then(|()| f.flush()).and_then(|()| {
            drop(f);
            fs::rename(&tmp, target)
        });
        if r.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        r
    }

    /// Removes the temporary files killed runs left behind, over an hour old (a run that is still
    /// writing has younger ones); nothing else. [`wipe`](Self::wipe) does it too; this is for a
    /// caller that only ever converts single missions.
    pub fn tidy(&self) -> Result<(), String> {
        self.check()?;
        remove_old_temps(&self.root, Some(MANIFEST));
        let mdir = self.missions();
        if mdir.is_dir() {
            remove_old_temps(&mdir, None);
        }
        Ok(())
    }

    /// A full run: removes the files the manifest lists (regular files with the content written),
    /// and the leftover temporary files of a killed run; then the manifest lists what remains.
    pub fn wipe(&mut self) -> Result<(), String> {
        self.check()?;
        let mdir = self.missions();
        // the manifest's own temporary files (a killed save) are in the output folder itself
        remove_old_temps(&self.root, Some(MANIFEST));
        // Edited files the policy keeps: they stay, and the manifest keeps remembering them
        let mut kept: BTreeSet<String> = BTreeSet::new();
        if mdir.is_dir() {
            remove_old_temps(&mdir, None);
            // the manifest's files go; the `.lua` files of the Python tool's earlier conversion, which
            // may have been edited since, are moved aside
            let mut names: BTreeSet<String> = self.manifest.iter().map(|(_, n)| n.clone()).collect();
            if let Ok(rd) = fs::read_dir(&mdir) {
                names.extend(
                    rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.to_lowercase().ends_with(".lua")),
                );
            }
            for n in names {
                let p = mdir.join(&n);
                if self.is_ours(&n, &p) {
                    self.check()?;
                    fs::remove_file(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                } else if n.to_lowercase().ends_with(".lua") && self.is_python_output(&p) {
                    self.move_aside(&n)?;
                } else if self.edited == Edited::Keep && self.is_edited(&n, &p) {
                    kept.insert(n);
                } else if self.edited == Edited::Replace && self.is_edited(&n, &p) {
                    // the player's edit is moved aside, never deleted before its replacement exists
                    self.move_edit_aside(&n)?;
                }
            }
        }
        self.manifest.retain(|(_, n)| kept.contains(n));
        if self.manifest_path().exists() {
            self.save_manifest()?;
        }
        Ok(())
    }

    /// Writes `missions/<name>` atomically (see the module documentation).
    pub fn write(&mut self, name: &str, bytes: &[u8]) -> Result<(), WriteError> {
        if !safe_name(name) {
            return Err(WriteError::Fatal(format!("refusing to write a file named {name:?}")));
        }
        // the folder is checked before it is created, and after
        self.check()?;
        fs::create_dir_all(&self.root).map_err(|e| format!("{}: {e}", self.root.display()))?;
        self.check()?;
        let mdir = self.missions();
        if fs::symlink_metadata(&mdir).is_err() {
            fs::create_dir(&mdir).map_err(|e| format!("{}: {e}", mdir.display()))?;
        }
        self.check()?;
        let target = mdir.join(name);
        match fs::symlink_metadata(&target) {
            Err(_) => {}
            Ok(_) if self.is_ours(name, &target) => {}
            Ok(_) if self.is_python_output(&target) => {
                self.move_aside(name).map_err(WriteError::Collision)?;
            }
            Ok(_) if self.edited == Edited::Keep && self.is_edited(name, &target) => return Err(WriteError::Kept),
            Ok(_) if self.edited == Edited::Replace && self.is_edited(name, &target) => self.move_edit_aside(name).map_err(WriteError::Collision)?,
            Ok(_) => {
                return Err(WriteError::Collision(format!(
                    "{} exists and this tool did not write it (or it changed since): refusing to overwrite it",
                    target.display()
                )));
            }
        }
        let h = sha_hex(bytes);
        // listed before the file appears: a killed run's file is still recognised as ours
        if !self.manifest.iter().any(|(mh, mn)| *mh == h && mn == name) {
            self.manifest.push((h.clone(), name.to_owned()));
            self.save_manifest()?;
        }
        self.check()?;
        self.atomic(&target, bytes).map_err(|e| format!("{}: {e}", target.display()))?;
        // the old content of this name is no longer ours to find
        self.manifest.retain(|(mh, mn)| mn != name || *mh == h);
        Ok(())
    }

    /// Ends the run: the manifest lists exactly the files written (and kept).
    pub fn finish(&self) -> Result<(), String> {
        if self.manifest.is_empty() && !self.manifest_path().exists() {
            return Ok(());
        }
        self.check()?;
        self.save_manifest()
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn keep_foreign(&self) -> bool {
        self.keep_foreign
    }
}

/// The scripts in the output folder `root` (as the caller has it; resolved here) that the tool
/// wrote and the player has edited since (file names in `missions/`, sorted); none when the folder
/// cannot be resolved or read. Reads the manifest and the files, writes nothing.
pub fn edited_scripts(root: &Path) -> Vec<String> {
    let Ok(resolved) = crate::paths::resolve(root) else { return Vec::new() };
    OutDir::inspect_with(root, resolved, false, Edited::Keep).map(|o| o.edited_names()).unwrap_or_default()
}
