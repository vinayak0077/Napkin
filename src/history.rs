// One file per remembered note in %LOCALAPPDATA%\Napkin: "path\n0|1\ntext". 1 = unsaved draft.
use std::{fs, io, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};
pub struct Note { pub id: String, pub path: Option<PathBuf>, pub draft: Option<String> }
fn dir() -> PathBuf { std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join("Napkin") }
pub fn new_id() -> String { format!("{}-{}.note", SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos()), std::process::id()) }
pub fn id_for(p: &Path) -> String {
    let h = p.to_string_lossy().to_lowercase().bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    format!("{h:x}.note")
}
fn atomic(p: &Path, s: &str) -> io::Result<()> {
    fs::create_dir_all(dir())?;
    let tmp = p.with_extension(format!("tmp{}", std::process::id()));
    fs::write(&tmp, s)?;
    fs::rename(tmp, p)
}
pub fn put(id: &str, path: Option<&Path>, draft: Option<&str>) -> io::Result<()> {
    let path = path.map_or(String::new(), |p| p.to_string_lossy().into_owned());
    atomic(&dir().join(id), &format!("{path}\n{}\n{}", draft.is_some() as u8, draft.unwrap_or("")))
}
pub fn remove(id: &str) { let _ = fs::remove_file(dir().join(id)); }
pub fn set_last(id: &str) -> io::Result<()> { atomic(&dir().join("last"), id) }
pub fn last() -> Option<Note> { get(&fs::read_to_string(dir().join("last")).ok()?) }
pub fn get(id: &str) -> Option<Note> {
    if !id.ends_with(".note") { return None }
    let s = fs::read_to_string(dir().join(id)).ok()?;
    let mut it = s.splitn(3, '\n');
    let (path, flag, text) = (it.next()?, it.next()?, it.next()?);
    Some(Note { id: id.into(), path: (!path.is_empty()).then(|| path.into()), draft: (flag == "1").then(|| text.into()) })
}
pub fn recent() -> Vec<Note> {
    let mut v: Vec<_> = fs::read_dir(dir()).into_iter().flatten().flatten()
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.file_name().into_string().ok()?))).collect();
    v.sort_by(|a, b| b.cmp(a));
    v.iter().filter_map(|(_, id)| get(id)).take(12).collect()
}
