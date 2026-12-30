use std::{io, path::Path};
struct Edit { at: usize, old: Vec<char>, new: Vec<char> }
pub struct Doc { pub t: Vec<char>, pub lines: Vec<usize>, pub caret: usize, pub anchor: usize, pub crlf: bool, bom: bool,
    done: Vec<Edit>, undone: Vec<Edit>, saved: Option<usize> }
impl Doc {
    pub fn new() -> Self { Doc { t: vec![], lines: vec![0], caret: 0, anchor: 0, crlf: true, bom: false, done: vec![], undone: vec![], saved: Some(0) } }
    pub fn dirty(&self) -> bool { self.saved != Some(self.done.len()) }
    pub fn mark_saved(&mut self) { self.saved = Some(self.done.len()) }
    pub fn sel(&self) -> (usize, usize) { (self.caret.min(self.anchor), self.caret.max(self.anchor)) }
    pub fn line_of(&self, i: usize) -> usize { self.lines.partition_point(|&s| s <= i) - 1 }
    pub fn line(&self, n: usize) -> (usize, usize) { (self.lines[n], self.lines.get(n + 1).map_or(self.t.len(), |&e| e - 1)) }
    // shortcut: rescans the whole text per edit; switch to a rope if multi-MB files lag
    fn index(&mut self) {
        self.lines.clear();
        self.lines.push(0);
        self.lines.extend(self.t.iter().enumerate().filter(|(_, &c)| c == '\n').map(|(i, _)| i + 1));
    }
    fn splice(&mut self, at: usize, len: usize, new: &[char]) {
        self.t.splice(at..at + len, new.iter().copied());
        self.caret = at + new.len();
        self.anchor = self.caret;
        self.index();
    }
    pub fn insert(&mut self, s: &str) {
        let (a, b) = self.sel();
        let new: Vec<char> = s.chars().collect();
        if a == b && new.is_empty() { return }
        let old = self.t[a..b].to_vec();
        if self.saved.is_some_and(|n| n > self.done.len()) { self.saved = None }
        self.splice(a, b - a, &new);
        self.undone.clear();
        self.done.push(Edit { at: a, old, new });
    }
    pub fn undo(&mut self) {
        if let Some(e) = self.done.pop() { self.splice(e.at, e.new.len(), &e.old); self.undone.push(e) }
    }
    pub fn redo(&mut self) {
        if let Some(e) = self.undone.pop() { self.splice(e.at, e.old.len(), &e.new); self.done.push(e) }
    }
    pub fn word(&self, mut i: usize, forward: bool) -> usize {
        let is = |c: char| c.is_alphanumeric() || c == '_';
        if forward {
            while i < self.t.len() && is(self.t[i]) { i += 1 }
            while i < self.t.len() && !is(self.t[i]) && self.t[i] != '\n' { i += 1 }
        } else {
            while i > 0 && !is(self.t[i - 1]) { i -= 1 }
            while i > 0 && is(self.t[i - 1]) { i -= 1 }
        }
        i
    }
}
pub fn parse(s: &str) -> Doc {
    let mut d = Doc::new();
    d.bom = s.starts_with('\u{feff}');
    d.crlf = s.contains("\r\n") || !s.contains('\n');
    d.t = s.trim_start_matches('\u{feff}').replace("\r\n", "\n").chars().collect();
    d.index();
    d
}
pub fn draft(s: &str) -> Doc { let mut d = parse(s); d.saved = None; d }
pub fn encode(d: &Doc) -> String {
    let mut s: String = d.t.iter().collect();
    if d.crlf { s = s.replace('\n', "\r\n") }
    if d.bom { s.insert(0, '\u{feff}') }
    s
}
pub fn read(p: &Path) -> io::Result<Doc> {
    Ok(parse(&String::from_utf8(std::fs::read(p)?).map_err(|_| io::Error::other("not a UTF-8 text file"))?))
}
pub fn write(p: &Path, d: &Doc) -> io::Result<()> {
    let mut tmp = p.as_os_str().to_owned();
    tmp.push(".napkin-tmp");
    std::fs::write(&tmp, encode(d))?;
    std::fs::rename(&tmp, p).inspect_err(|_| { let _ = std::fs::remove_file(&tmp); })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edit_undo_roundtrip() {
        let mut d = Doc::new();
        d.insert("a\nb");
        assert_eq!(d.lines, [0, 2]);
        d.mark_saved();
        d.undo();
        assert!(d.dirty() && d.t.is_empty());
        d.redo();
        assert!(!d.dirty());
        let p = std::env::temp_dir().join("napkin-test.txt");
        write(&p, &d).unwrap();
        assert_eq!(read(&p).unwrap().t, d.t);
    }
}
