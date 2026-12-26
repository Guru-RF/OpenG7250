// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `g7250ctl report day DIR`: a radio day's folder as one archive for spec to take as data. The
//! data files (measurement-protocols.md 0.5), the CSVs, result files and logs, with
//! SHA256SUMS and a summary. A secret file is never packed; a file that holds the local home
//! folder's path stops the archive, so that nothing of the bench machine goes out.

use std::fmt::Write as _;
use std::path::Path;

use g7250_proto::mgmt::auth::sha256;

use crate::render::Json;

/// One file of the day folder, by its path inside the folder.
#[derive(Clone, Debug, PartialEq)]
pub struct DayFile {
    pub name: String,
    pub data: Vec<u8>,
}

/// Why a file is left out, if it is.
pub fn left_out(name: &str, data: &[u8]) -> Option<&'static str> {
    let base = name.rsplit('/').next().unwrap_or(name).to_ascii_lowercase();
    if base.contains("secret") || base.contains(".key") || base.ends_with("key") || base.starts_with(".persona") {
        return Some("a secret or key file, by its name");
    }
    let text = String::from_utf8_lossy(data);
    if text.trim().len() == 64 && text.trim().chars().all(|c| c.is_ascii_hexdigit()) {
        return Some("a secret (64 hex digits)");
    }
    if base.ends_with(".tar") || base.ends_with(".tar.gz") {
        return Some("an archive");
    }
    None
}

/// A data file of 0.5, as the summary shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct DataFile {
    pub name: String,
    pub parameter: String,
    pub verdict: String,
    pub date: String,
    /// The ids of the checks that did not pass.
    pub failed: Vec<String>,
}

/// The value of `"key": "..."` at its first place in a JSON text (the data files are written by
/// g7250ctl, one field per line, so no parser is needed).
fn field(text: &str, key: &str) -> Option<String> {
    let at = text.find(&format!("\"{key}\": \""))? + key.len() + 5;
    Some(text[at..].split('"').next()?.to_string())
}

pub fn data_file(name: &str, data: &[u8]) -> Option<DataFile> {
    let t = std::str::from_utf8(data).ok()?;
    if !name.ends_with(".json") || field(t, "format").as_deref() != Some(crate::measure::datafile::FORMAT) {
        return None;
    }
    let failed = t.split("{\"id\":\"").skip(1).filter(|c| c.contains("\"pass\":false")).filter_map(|c| c.split('"').next().map(String::from)).collect();
    Some(DataFile { name: name.into(), parameter: field(t, "parameter")?, verdict: field(t, "verdict")?, date: field(t, "date").unwrap_or_default(), failed })
}

/// `sha256sum` format: the hex digest, two spaces, the path.
pub fn sums(files: &[DayFile]) -> String {
    files.iter().map(|f| format!("{}  {}\n", sha256(&f.data).iter().map(|b| format!("{b:02x}")).collect::<String>(), f.name)).collect()
}

/// The files that hold `home` (the local home folder's path): a path of the bench machine.
pub fn local_paths<'a>(files: &'a [DayFile], home: &str) -> Vec<&'a str> {
    if home.len() < 2 {
        return Vec::new();
    }
    files.iter().filter(|f| f.data.windows(home.len()).any(|w| w == home.as_bytes())).map(|f| f.name.as_str()).collect()
}

pub struct Summary<'a> {
    pub folder: &'a str,
    pub version: &'a str,
    pub made: &'a str,
    pub files: &'a [DayFile],
    pub data: &'a [DataFile],
    pub left_out: &'a [(String, &'static str)],
}

impl Summary<'_> {
    pub fn text(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "g7250ctl report day: {}", self.folder);
        let _ = writeln!(s, "made {} by g7250ctl {}", self.made, self.version);
        let _ = writeln!(s, "{} files, SHA-256 of each in SHA256SUMS", self.files.len());
        let _ = writeln!(s, "\ndata files (measurement-protocols.md 0.5):");
        if self.data.is_empty() {
            let _ = writeln!(s, "  none");
        }
        for d in self.data {
            let _ = writeln!(s, "  {:<9} {:<5} {}  {}{}", d.parameter, d.verdict, d.date, d.name, if d.failed.is_empty() { String::new() } else { format!("  failed: {}", d.failed.join(", ")) });
        }
        if !self.left_out.is_empty() {
            let _ = writeln!(s, "\nleft out:");
            for (n, why) in self.left_out {
                let _ = writeln!(s, "  {n}: {why}");
            }
        }
        s
    }

    pub fn json(&self) -> String {
        let data = Json::array(self.data.iter().map(|d| {
            Json::obj().s("file", &d.name).s("parameter", &d.parameter).s("verdict", &d.verdict).s("date", &d.date).raw("failed", Json::array(d.failed.iter().map(|f| Json::str(f)))).end()
        }));
        let left = Json::array(self.left_out.iter().map(|(n, w)| Json::obj().s("file", n).s("why", w).end()));
        Json::obj().s("folder", self.folder).s("version", self.version).s("made", self.made).raw("files", self.files.len()).raw("data_files", data).raw("left_out", left).end() + "\n"
    }
}

/// Every regular file under `dir`, by its path inside it, sorted; folders are walked.
pub fn read_folder(dir: &Path) -> std::io::Result<Vec<DayFile>> {
    let mut out = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), String::new())];
    while let Some((d, prefix)) = stack.pop() {
        for e in std::fs::read_dir(&d)? {
            let e = e?;
            let name = format!("{prefix}{}", e.file_name().to_string_lossy());
            let t = e.file_type()?;
            if t.is_dir() {
                stack.push((e.path(), format!("{name}/")));
            } else if t.is_file() {
                out.push(DayFile { name, data: std::fs::read(e.path())? });
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(name: &str, data: &str) -> DayFile {
        DayFile { name: name.into(), data: data.as_bytes().to_vec() }
    }

    #[test]
    fn secrets_and_archives_are_left_out() {
        assert!(left_out("secret.txt", b"x").is_some());
        assert!(left_out("bench/MY.SECRET", b"x").is_some());
        assert!(left_out(".persona-auth-key", b"x").is_some());
        assert!(left_out("radio.key", b"x").is_some());
        assert!(left_out("s.txt", format!("{}\n", "ab".repeat(32)).as_bytes()).unwrap().contains("64 hex"));
        assert!(left_out("old-day.tar", b"x").is_some());
        assert_eq!(left_out("rx-1.txt", b"# ksps ...\n48 1 2 3 4 5 6\n"), None);
        assert_eq!(left_out("supply.csv", b"unix_time,label\n"), None);
    }

    #[test]
    fn data_files_and_their_failed_checks() {
        let j = "{\n  \"format\": \"g7250-measurement/1\",\n  \"parameter\": \"P-SEN-1\",\n  \"date\": \"2026-12-15T10:00:00Z\",\n  \"checks\": [\n    {\"id\":\"2.1-N\",\"pass\":false,\"detail\":\"N\"},\n    {\"id\":\"2.2-a\",\"pass\":true,\"detail\":\"\"}\n  ],\n  \"verdict\": \"fail\"\n}\n";
        let d = data_file("x.json", j.as_bytes()).unwrap();
        assert_eq!((d.parameter.as_str(), d.verdict.as_str(), d.date.as_str(), d.failed.clone()), ("P-SEN-1", "fail", "2026-12-15T10:00:00Z", vec!["2.1-N".to_string()]));
        assert_eq!(data_file("x.json", b"{\"format\": \"other\"}"), None);
        assert_eq!(data_file("x.txt", j.as_bytes()), None);
    }

    #[test]
    fn sums_and_local_paths() {
        let files = [f("a.txt", "abc"), f("b.txt", "seen at /home/op/day")];
        assert_eq!(sums(&files[..1]), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  a.txt\n");
        assert_eq!(local_paths(&files, "/home/op"), vec!["b.txt"]);
        assert!(local_paths(&files, "").is_empty());
    }

    #[test]
    fn the_summary() {
        let files = [f("a.json", "")];
        let data = [DataFile { name: "a.json".into(), parameter: "P-PWR-1".into(), verdict: "pass".into(), date: "d".into(), failed: vec![] }];
        let left = [("secret.txt".to_string(), "a secret or key file, by its name")];
        let s = Summary { folder: "day1", version: "0.1.0", made: "2026-12-15T18:00:00Z", files: &files, data: &data, left_out: &left };
        let t = s.text();
        assert!(t.contains("  P-PWR-1   pass  d  a.json\n") && t.contains("left out:\n  secret.txt: a secret"), "{t}");
        assert!(s.json().contains("\"data_files\":[{\"file\":\"a.json\",\"parameter\":\"P-PWR-1\",\"verdict\":\"pass\",\"date\":\"d\",\"failed\":[]}]"));
    }
}
