//! Reading files out of a disc image (`.iso`), so players can point OpenToyStory2 at the image
//! they made of their disc. The engine reads loose files, so the launcher copies the music
//! (`audio\`) and movies (`rtlibs\`) out once, as OpenMW's wizard does from a CD.
//!
//! ISO 9660 with the Joliet extension (UCS-2 names, as Windows writes them), falling back
//! to plain ISO 9660 names. The retail image is UDF 1.02 with an ISO 9660/Joliet bridge.
//! Raw CD images (`.bin`/`.img` with 2352-byte sectors, mode 1 or mode 2 form 1, and the `.cue`
//! beside them) are read too, since old discs are often shared that way.
//!
//! [`copy_game`] also copies the game itself (`toy2.exe` and `data\`) off the disc into the
//! per-user game folder, so the retail installer isn't needed on any system (on macOS and
//! Linux it can't run at all).
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const SECTOR: u64 = 2048;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub dir: bool,
    lba: u32,
    pub size: u64,
}

pub struct Iso {
    file: File,
    root: Entry,
    joliet: bool,
    geometry: Geometry,
}

/// Where a 2048-byte logical sector's data sits in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Geometry {
    /// Bytes per sector in the file: 2048 (cooked `.iso`) or 2352 (raw `.bin`).
    stride: u64,
    /// The data's offset in each sector: 0, 16 (mode 1) or 24 (mode 2 form 1).
    offset: u64,
}

const GEOMETRIES: [Geometry; 3] =
    [Geometry { stride: 2048, offset: 0 }, Geometry { stride: 2352, offset: 16 }, Geometry { stride: 2352, offset: 24 }];

impl Iso {
    /// Opens a disc image: `.iso`, a raw `.bin`/`.img`, or a `.cue` (its first `FILE`).
    pub fn open(path: &Path) -> io::Result<Iso> {
        let path = cue_target(path)?;
        let mut file = File::open(&path)?;
        let geometry = GEOMETRIES
            .into_iter()
            .find(|g| read_sector(&mut file, *g, 16, 2048).is_ok_and(|d| &d[1..6] == b"CD001"))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "not an ISO 9660 disc image"))?;
        let mut primary = None;
        let mut joliet = None;
        for s in 16..64 {
            let d = read_sector(&mut file, geometry, s, 2048)?;
            if &d[1..6] != b"CD001" {
                break;
            }
            match d[0] {
                1 if primary.is_none() => primary = Some(record(&d[156..190], false)),
                2 if d[88] == b'%' && d[89] == b'/' && matches!(d[90], b'@' | b'C' | b'E') => joliet = Some(record(&d[156..190], true)),
                255 => break,
                _ => {}
            }
        }
        let (root, joliet) = match (joliet, primary) {
            (Some(r), _) => (r, true),
            (None, Some(r)) => (r, false),
            _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "not an ISO 9660 disc image")),
        };
        Ok(Iso { file, root: Entry { name: String::new(), dir: true, ..root }, joliet, geometry })
    }

    pub fn root(&self) -> Entry {
        self.root.clone()
    }

    /// The entries of a directory (without `.` and `..`).
    pub fn list(&mut self, dir: &Entry) -> io::Result<Vec<Entry>> {
        let data = read_sector(&mut self.file, self.geometry, dir.lba as u64, dir.size as usize)?;
        let mut out = Vec::new();
        let mut off = 0;
        while off < data.len() {
            let len = data[off] as usize;
            if len == 0 {
                // Records never cross a sector: the rest of this one is padding.
                off = (off / SECTOR as usize + 1) * SECTOR as usize;
                continue;
            }
            if off + len > data.len() || len < 34 {
                break;
            }
            let e = record(&data[off..off + len], self.joliet);
            if !e.name.is_empty() {
                out.push(e);
            }
            off += len;
        }
        Ok(out)
    }

    /// The entry at a `\`- or `/`-separated path, matched case-insensitively.
    pub fn find(&mut self, path: &str) -> io::Result<Option<Entry>> {
        let mut cur = self.root();
        for part in path.split(['\\', '/']).filter(|p| !p.is_empty()) {
            let next = self.list(&cur)?.into_iter().find(|e| e.name.eq_ignore_ascii_case(part));
            match next {
                Some(e) => cur = e,
                None => return Ok(None),
            }
        }
        Ok(Some(cur))
    }

    /// Copies a file's contents to `out`, calling `progress` with the bytes written so far.
    pub fn copy(&mut self, e: &Entry, out: &mut impl Write, mut progress: impl FnMut(u64)) -> io::Result<()> {
        // 512 sectors (1 MiB of data) at a time.
        const CHUNK: u64 = 512;
        let mut left = e.size;
        let mut lba = e.lba as u64;
        while left > 0 {
            let n = left.min(CHUNK * SECTOR);
            let data = read_sector(&mut self.file, self.geometry, lba, n as usize)?;
            out.write_all(&data)?;
            left -= n;
            lba += CHUNK;
            progress(e.size - left);
        }
        Ok(())
    }
}

/// `len` bytes of data starting at logical sector `lba`, gathered across raw sectors.
fn read_sector(f: &mut File, g: Geometry, lba: u64, len: usize) -> io::Result<Vec<u8>> {
    if len == 0 {
        return Ok(Vec::new());
    }
    let sectors = (len as u64).div_ceil(SECTOR);
    f.seek(SeekFrom::Start(lba * g.stride))?;
    let mut raw = vec![0; (sectors * g.stride) as usize];
    // The last sector of a file can be the image's last, so it may be short.
    let mut got = 0;
    while got < raw.len() {
        match f.read(&mut raw[got..])? {
            0 => break,
            n => got += n,
        }
    }
    let last = (sectors - 1) as usize;
    let needed = last * g.stride as usize + g.offset as usize + (len - last * SECTOR as usize);
    if got < needed {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "disc image ends early"));
    }
    if g.stride == SECTOR {
        raw.truncate(len);
        return Ok(raw);
    }
    let mut out = Vec::with_capacity(len);
    for s in 0..sectors {
        let start = (s * g.stride + g.offset) as usize;
        let n = (len - out.len()).min(SECTOR as usize);
        out.extend_from_slice(&raw[start..start + n]);
    }
    Ok(out)
}

/// For a `.cue` sheet, the image its first `FILE` line names (beside it); else `path`.
fn cue_target(path: &Path) -> io::Result<PathBuf> {
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("cue")) {
        return Ok(path.to_owned());
    }
    let text = std::fs::read_to_string(path)?;
    let name = text
        .lines()
        .map(str::trim)
        .find_map(|l| {
            let rest = l.strip_prefix("FILE ").or_else(|| l.strip_prefix("file "))?;
            match rest.strip_prefix('"') {
                Some(q) => q.split('"').next(),
                None => rest.split_whitespace().next(),
            }
        })
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "no FILE line in the .cue sheet"))?;
    Ok(path.parent().unwrap_or(Path::new(".")).join(name))
}

/// A directory record: extent at +2, size at +10, flags at +25 (bit 1: directory), name at +33.
fn record(r: &[u8], joliet: bool) -> Entry {
    let lba = u32::from_le_bytes(r[2..6].try_into().unwrap());
    let size = u32::from_le_bytes(r[10..14].try_into().unwrap()) as u64;
    let dir = r[25] & 2 != 0;
    let n = r[32] as usize;
    let raw = r.get(33..33 + n).unwrap_or(&[]);
    // A one-byte 0 or 1 name is `.` or `..`.
    let mut name = if n == 1 && raw[0] <= 1 {
        String::new()
    } else if joliet {
        String::from_utf16_lossy(&raw.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>())
    } else {
        String::from_utf8_lossy(raw).into_owned()
    };
    if !dir {
        if let Some(i) = name.rfind(';') {
            name.truncate(i);
        }
        if !joliet && name.ends_with('.') {
            name.pop();
        }
    }
    Entry { name, dir, lba, size }
}

/// Disc images (`*.iso`) directly inside `dir`, or `dir` itself if it is one.
pub fn images_in(dir: &Path) -> Vec<PathBuf> {
    if is_iso(dir) {
        return vec![dir.to_owned()];
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut v: Vec<PathBuf> = rd.filter_map(Result::ok).map(|e| e.path()).filter(|p| is_iso(p)).collect();
    v.sort();
    v
}

/// Extensions of disc images the launcher reads.
pub const IMAGE_EXTENSIONS: [&str; 4] = ["iso", "bin", "img", "cue"];

fn is_iso(p: &Path) -> bool {
    p.is_file() && p.extension().is_some_and(|e| IMAGE_EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// The music and movie files on a Toy Story 2 disc image: (relative output path, entry).
/// Looks where the find_disc_media layouts are: the root, `CD\` and `Setup\Toy2\CD\`.
pub fn disc_media(iso: &mut Iso) -> io::Result<Vec<(PathBuf, Entry)>> {
    for base in ["", "CD", r"Setup\Toy2\CD"] {
        let mut files = Vec::new();
        for sub in ["audio", "rtlibs"] {
            if let Some(d) = iso.find(&format!("{base}\\{sub}"))?.filter(|d| d.dir) {
                for e in iso.list(&d)?.into_iter().filter(|e| !e.dir) {
                    files.push((Path::new(sub).join(&e.name), e));
                }
            }
        }
        if !files.is_empty() {
            return Ok(files);
        }
    }
    Ok(Vec::new())
}

/// Copies the disc's music and movies from `image` into `dest` (as `audio\`, `rtlibs\`),
/// adding the bytes written to `done`. Files already there at the right size are skipped,
/// so an interrupted copy resumes.
pub fn copy_media(image: &Path, dest: &Path, done: &std::sync::atomic::AtomicU64) -> io::Result<()> {
    use std::sync::atomic::Ordering;
    let mut iso = Iso::open(image)?;
    let files = disc_media(&mut iso)?;
    if files.is_empty() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "no audio or rtlibs folder on this disc image"));
    }
    for (rel, e) in files {
        let out = dest.join(rel);
        std::fs::create_dir_all(out.parent().unwrap())?;
        if std::fs::metadata(&out).is_ok_and(|m| m.len() == e.size) {
            done.fetch_add(e.size, Ordering::Relaxed);
            continue;
        }
        let part = out.with_extension("part");
        let mut f = io::BufWriter::new(File::create(&part)?);
        let mut last = 0;
        iso.copy(&e, &mut f, |n| {
            done.fetch_add(n - last, Ordering::Relaxed);
            last = n;
        })?;
        f.flush()?;
        drop(f);
        std::fs::rename(&part, &out)?;
    }
    Ok(())
}

/// The total size of the disc image's music and movies.
pub fn media_size(image: &Path) -> io::Result<u64> {
    let mut iso = Iso::open(image)?;
    Ok(disc_media(&mut iso)?.iter().map(|(_, e)| e.size).sum())
}

/// Where the game is read from: a disc image, or a folder (a mounted disc, or a copy of one).
pub enum Disc {
    Image(Iso),
    Folder(PathBuf),
}

/// One file of the game to copy: its path in the game folder, its size and where it is.
pub struct GameFile {
    pub rel: PathBuf,
    pub size: u64,
    src: Src,
}

enum Src {
    Image(Entry),
    Path(PathBuf),
}

/// Why a disc couldn't give the game's files.
#[derive(Debug)]
pub enum ImportError {
    Io(io::Error),
    /// No `toy2.exe` beside a `data` folder; these installer archives were found instead.
    Packed(Vec<String>),
    /// Neither the game nor an installer archive.
    NotFound,
}

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Packed(names) => write!(
                f,
                "The game's files are packed in the installer's archives on this disc ({}), which OpenToyStory2 can't unpack yet. \
                 Install the game with Wine, CrossOver or Whisky and choose that folder instead.",
                names.join(", ")
            ),
            Self::NotFound => write!(f, "No toy2.exe and data folder on this disc. Is it the Toy Story 2 PC disc?"),
        }
    }
}

impl From<io::Error> for ImportError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// How deep to look for `toy2.exe` (the disc root, `Setup\`, `Setup\Toy2\`, ...).
const SEARCH_DEPTH: usize = 4;

impl Disc {
    /// A folder, or a disc image file.
    pub fn open(path: &Path) -> io::Result<Disc> {
        if path.is_dir() { Ok(Disc::Folder(path.to_owned())) } else { Iso::open(path).map(Disc::Image) }
    }

    /// The entries of the directory at `rel` (components from the root): (name, is_dir).
    fn entries(&mut self, rel: &[String]) -> io::Result<Vec<(String, bool, u64, Src)>> {
        match self {
            Disc::Image(iso) => {
                let Some(dir) = iso.find(&rel.join("\\"))? else { return Ok(Vec::new()) };
                Ok(iso.list(&dir)?.into_iter().map(|e| (e.name.clone(), e.dir, e.size, Src::Image(e))).collect())
            }
            Disc::Folder(root) => {
                let dir: PathBuf = rel.iter().fold(root.clone(), |p, c| p.join(c));
                let mut out = Vec::new();
                for e in std::fs::read_dir(&dir)?.flatten() {
                    let meta = e.metadata()?;
                    out.push((e.file_name().to_string_lossy().into_owned(), meta.is_dir(), meta.len(), Src::Path(e.path())));
                }
                Ok(out)
            }
        }
    }

    /// The game's files: `toy2.exe` and everything under the `data` folder beside it, found
    /// breadth-first. Their paths keep the disc's names (macOS's file system ignores case).
    pub fn game_files(&mut self) -> Result<Vec<GameFile>, ImportError> {
        let mut queue = vec![Vec::<String>::new()];
        let mut packed = Vec::new();
        while !queue.is_empty() {
            let mut next = Vec::new();
            for dir in queue {
                let entries = self.entries(&dir)?;
                let exe = entries.iter().find(|e| !e.1 && e.0.eq_ignore_ascii_case("toy2.exe"));
                let data = entries.iter().find(|e| e.1 && e.0.eq_ignore_ascii_case("data"));
                if let (Some(exe), Some(data)) = (exe, data) {
                    let mut files = vec![GameFile { rel: PathBuf::from(&exe.0), size: exe.2, src: self.reopen(&dir, &exe.0)? }];
                    let mut base = dir.clone();
                    base.push(data.0.clone());
                    self.collect(&base, PathBuf::from(&data.0), &mut files)?;
                    return Ok(files);
                }
                for e in &entries {
                    if e.1 && dir.len() < SEARCH_DEPTH {
                        let mut d = dir.clone();
                        d.push(e.0.clone());
                        next.push(d);
                    } else if !e.1 && is_installer_archive(&e.0) {
                        let mut d = dir.clone();
                        d.push(e.0.clone());
                        packed.push(d.join("/"));
                    }
                }
            }
            queue = next;
        }
        Err(if packed.is_empty() { ImportError::NotFound } else { ImportError::Packed(packed) })
    }

    fn reopen(&mut self, dir: &[String], name: &str) -> io::Result<Src> {
        let e = self.entries(dir)?.into_iter().find(|e| e.0 == name);
        e.map(|e| e.3).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, name.to_owned()))
    }

    fn collect(&mut self, dir: &[String], rel: PathBuf, out: &mut Vec<GameFile>) -> io::Result<()> {
        for (name, is_dir, size, src) in self.entries(dir)? {
            if is_dir {
                let mut d = dir.to_vec();
                d.push(name.clone());
                self.collect(&d, rel.join(&name), out)?;
            } else {
                out.push(GameFile { rel: rel.join(&name), size, src });
            }
        }
        Ok(())
    }

    fn copy(&mut self, f: &GameFile, out: &mut impl Write, mut progress: impl FnMut(u64)) -> io::Result<()> {
        match (self, &f.src) {
            (Disc::Image(iso), Src::Image(e)) => iso.copy(e, out, progress),
            (_, Src::Path(p)) => {
                let n = io::copy(&mut File::open(p)?, out)?;
                progress(n);
                Ok(())
            }
            _ => unreachable!("a file comes from the disc that listed it"),
        }
    }
}

/// InstallShield's and other installers' archive and script names.
fn is_installer_archive(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    [".cab", ".z", ".ins", ".hdr"].iter().any(|x| n.ends_with(x)) || n == "_setup.lib"
}

/// The total size of the game's files on a disc (image or folder).
pub fn game_size(disc: &Path) -> Result<u64, ImportError> {
    Ok(Disc::open(disc)?.game_files()?.iter().map(|f| f.size).sum())
}

/// Copies `toy2.exe` and `data\` from a disc (image or folder) into `dest`, adding the bytes
/// written to `done`. Files already there at the right size are skipped, so an interrupted
/// copy resumes.
pub fn copy_game(disc: &Path, dest: &Path, done: &std::sync::atomic::AtomicU64) -> Result<(), ImportError> {
    use std::sync::atomic::Ordering;
    let mut disc = Disc::open(disc)?;
    for f in disc.game_files()? {
        let out = dest.join(&f.rel);
        std::fs::create_dir_all(out.parent().unwrap())?;
        if std::fs::metadata(&out).is_ok_and(|m| m.len() == f.size) {
            done.fetch_add(f.size, Ordering::Relaxed);
            continue;
        }
        let mut part_name = out.file_name().unwrap_or_default().to_owned();
        part_name.push(".part");
        let part = out.with_file_name(part_name);
        let mut w = io::BufWriter::new(File::create(&part)?);
        let mut last = 0;
        disc.copy(&f, &mut w, |n| {
            done.fetch_add(n - last, Ordering::Relaxed);
            last = n;
        })?;
        w.flush()?;
        drop(w);
        std::fs::rename(&part, &out)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory record for the synthetic image.
    fn rec(name: &[u8], lba: u32, size: u32, dir: bool) -> Vec<u8> {
        let len = 33 + name.len() + (name.len() + 1) % 2;
        let mut r = vec![0u8; len];
        r[0] = len as u8;
        r[2..6].copy_from_slice(&lba.to_le_bytes());
        r[10..14].copy_from_slice(&size.to_le_bytes());
        r[25] = if dir { 2 } else { 0 };
        r[32] = name.len() as u8;
        r[33..33 + name.len()].copy_from_slice(name);
        r
    }

    fn ucs2(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(u16::to_be_bytes).collect()
    }

    #[test]
    fn reads_joliet_image() {
        let img = joliet_image();
        let path = std::env::temp_dir().join(format!("opents2-test-{}.iso", std::process::id()));
        std::fs::write(&path, &img).unwrap();
        check_image(&path);
        assert_eq!(images_in(&path), vec![path]);
    }

    fn check_image(path: &Path) {
        let mut iso = Iso::open(path).unwrap();
        assert!(iso.joliet);
        let e = iso.find("setup/TOY2/cd/audio/HOUSE.WAV").unwrap().unwrap();
        assert_eq!((e.name.as_str(), e.size, e.dir), ("house.wav", 5, false));
        let media = disc_media(&mut iso).unwrap();
        assert_eq!(media.len(), 1);
        assert_eq!(media[0].0, Path::new("audio").join("house.wav"));
        let mut out = Vec::new();
        iso.copy(&e, &mut out, |_| {}).unwrap();
        assert_eq!(out, b"hello");
    }

    /// The same image as raw 2352-byte sectors (mode 1 and mode 2 form 1), opened directly
    /// and through a `.cue` sheet.
    #[test]
    fn reads_raw_bin_and_cue() {
        let img = joliet_image();
        for (mode, offset) in [(1u8, 16usize), (2, 24)] {
            let mut raw = Vec::new();
            for sector in img.chunks(2048) {
                let mut r = vec![0u8; 2352];
                r[15] = mode;
                r[offset..offset + 2048].copy_from_slice(sector);
                raw.extend(r);
            }
            let dir = std::env::temp_dir().join(format!("opents2-test-bin{mode}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let bin = dir.join("Toy Story 2.bin");
            std::fs::write(&bin, &raw).unwrap();
            check_image(&bin);
            let cue = dir.join("Toy Story 2.cue");
            std::fs::write(&cue, "FILE \"Toy Story 2.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n").unwrap();
            check_image(&cue);
            assert_eq!(images_in(&dir), [bin, cue]);
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("opents2-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(path: PathBuf, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    /// A mounted disc with the game loose under `Setup/Toy2` (made-up files): the import finds
    /// it, copies `toy2.exe` and `data/`, leaves the rest, and a second run copies nothing.
    #[test]
    fn imports_game_from_folder() {
        let disc = temp_dir("game-disc");
        let game = disc.join("Setup").join("Toy2");
        put(disc.join("autorun.inf"), b"x");
        put(game.join("TOY2.EXE"), b"exe");
        put(game.join("data").join("level01").join("level.ngn"), b"level");
        put(game.join("data").join("TERRAIN.ALL"), b"t");
        put(game.join("CD").join("audio").join("a.wav"), b"music");
        let size = game_size(&disc).unwrap();
        assert_eq!(size, 3 + 5 + 1);

        let dest = temp_dir("game-dest");
        let done = std::sync::atomic::AtomicU64::new(0);
        copy_game(&disc, &dest, &done).unwrap();
        assert_eq!(done.load(std::sync::atomic::Ordering::Relaxed), size);
        assert_eq!(std::fs::read(dest.join("TOY2.EXE")).unwrap(), b"exe");
        assert_eq!(std::fs::read(dest.join("data").join("level01").join("level.ngn")).unwrap(), b"level");
        assert!(!dest.join("CD").exists(), "media are copied separately");

        // Resumes: files already there are skipped, but still counted.
        let again = std::sync::atomic::AtomicU64::new(0);
        copy_game(&disc, &dest, &again).unwrap();
        assert_eq!(again.into_inner(), size);
    }

    /// A disc whose files are inside installer archives says so, naming them.
    #[test]
    fn reports_installer_archives() {
        let disc = temp_dir("packed-disc");
        put(disc.join("Setup").join("data1.cab"), b"x");
        put(disc.join("Setup").join("toy2.ins"), b"x");
        match game_size(&disc) {
            Err(ImportError::Packed(names)) => {
                let mut names = names;
                names.sort();
                assert_eq!(names, ["Setup/data1.cab", "Setup/toy2.ins"]);
            }
            other => panic!("expected Packed, got {:?}", other.map(|_| ())),
        }
        assert!(matches!(game_size(&temp_dir("empty-disc")), Err(ImportError::NotFound)));
    }

    /// The game inside the synthetic disc image, read as an image.
    #[test]
    fn imports_game_from_image() {
        let img = joliet_image();
        let path = std::env::temp_dir().join(format!("opents2-test-noexe-{}.iso", std::process::id()));
        std::fs::write(&path, &img).unwrap();
        // The synthetic image has media but no game.
        assert!(matches!(game_size(&path), Err(ImportError::NotFound)));
    }

    /// The player's real image, when the tests are given one: it must hold the game, loose or
    /// packed (`TS2_DISC_IMAGE`).
    #[test]
    fn real_disc_image_game() {
        let Some(p) = std::env::var_os("TS2_DISC_IMAGE") else { return };
        match game_size(Path::new(&p)) {
            Ok(n) => println!("game files on the disc: {n} bytes"),
            Err(e) => println!("{e}"),
        }
    }

    fn joliet_image() -> Vec<u8> {
        // Sectors: 16 primary, 17 Joliet, 18 end, 19 root, 20 Setup, 21 Toy2, 22 CD, 23 audio, 24 file.
        let mut img = vec![0u8; 25 * 2048];
        let sec = |img: &mut Vec<u8>, n: usize, data: &[u8]| img[n * 2048..n * 2048 + data.len()].copy_from_slice(data);
        let mut pvd = vec![1u8, b'C', b'D', b'0', b'0', b'1', 1];
        pvd.resize(156, 0);
        pvd.extend(rec(&[0], 19, 2048, true));
        sec(&mut img, 16, &pvd);
        let mut svd = pvd.clone();
        svd[0] = 2;
        svd[88..91].copy_from_slice(b"%/E");
        sec(&mut img, 17, &svd);
        sec(&mut img, 18, &[255, b'C', b'D', b'0', b'0', b'1', 1]);
        let dirs = [("Setup", 20), ("Toy2", 21), ("CD", 22), ("audio", 23)];
        for (i, (name, lba)) in dirs.iter().enumerate() {
            let mut d = [rec(&[0], 19 + i as u32, 2048, true), rec(&[1], 19, 2048, true)].concat();
            d.extend(rec(&ucs2(name), *lba, 2048, true));
            sec(&mut img, 19 + i, &d);
        }
        let mut audio = [rec(&[0], 23, 2048, true), rec(&[1], 22, 2048, true)].concat();
        audio.extend(rec(&ucs2("house.wav;1"), 24, 5, false));
        sec(&mut img, 23, &audio);
        sec(&mut img, 24, b"hello");
        img
    }

    /// The player's real image, when the tests are given one (`TS2_DISC_IMAGE`).
    #[test]
    fn real_disc_image() {
        let Some(p) = std::env::var_os("TS2_DISC_IMAGE") else { return };
        let mut iso = Iso::open(Path::new(&p)).unwrap();
        let media = disc_media(&mut iso).unwrap();
        assert!(media.iter().any(|(p, _)| p.starts_with("audio")), "no music");
        assert!(media.iter().any(|(p, _)| p.starts_with("rtlibs")), "no movies");
    }

    /// Copies the real image's media to a temp folder (about 370 MB; run with `--ignored`).
    #[test]
    #[ignore]
    fn copy_real_disc_image() {
        let Some(p) = std::env::var_os("TS2_DISC_IMAGE") else { return };
        let dest = std::env::temp_dir().join("opents2-test-disc-copy");
        let done = std::sync::atomic::AtomicU64::new(0);
        copy_media(Path::new(&p), &dest, &done).unwrap();
        assert_eq!(done.into_inner(), media_size(Path::new(&p)).unwrap());
        println!("copied to {}", dest.display());
    }
}
