//! A whole folder with all that is in it, as far down as an answer has room for.

use super::is_folder;
use serde_json::Value;
use std::fs;
use std::path::Path;

/// Folders that nobody looks through, and that hold a great deal.
pub const LEFT_OUT: [&str; 8] = [
    "node_modules",
    ".git",
    "target",
    "dist",
    "build",
    ".svelte-kit",
    ".next",
    ".cache",
];

/// The most files and folders in one answer. A larger folder is cut off further
/// down, the same everywhere, so that all of its upper levels are there.
const MOST: usize = 60_000;

/// `links`: also what is in the folders that links lead to.
pub fn write(path: &str, links: bool, out: &mut String) -> Result<(), String> {
    let root = Path::new(path);
    if !root.is_dir() {
        return Err(format!("Not a directory: {path}"));
    }
    write_up_to(MOST, root, links, out);
    Ok(())
}

fn write_up_to(most: usize, root: &Path, links: bool, out: &mut String) {
    let start = out.len();
    let mut tree = Tree {
        left: most,
        cut: false,
        links,
        out,
    };
    let levels = tree.levels(root, most);
    tree.left = if levels <= 1 { usize::MAX } else { most };
    tree.out.push_str(r#"{"nodes":"#);
    if tree.folder(root, levels).is_none() {
        // It has grown since it was counted.
        tree.out.truncate(start);
        tree.out.push_str(r#"{"nodes":"#);
        tree.left = usize::MAX;
        tree.folder(root, 1);
        tree.cut = true;
    }
    let cut = tree.cut;
    out.push_str(&format!(r#","truncated":{cut}}}"#));
}

struct Tree<'a> {
    /// How many more there may be.
    left: usize,
    /// There is a folder whose contents are not in it.
    cut: bool,
    links: bool,
    out: &'a mut String,
}

impl Tree<'_> {
    /// The entries of a folder that belong into the tree, and whether each is a
    /// folder.
    fn entries(folder: &Path) -> impl Iterator<Item = (String, bool, bool)> {
        let entries = fs::read_dir(folder).into_iter().flatten().flatten();
        entries.filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let is_dir = is_folder(&entry);
            let link = is_dir && entry.file_type().is_ok_and(|kind| kind.is_symlink());
            (!is_dir || !LEFT_OUT.contains(&name.as_str())).then_some((name, is_dir, link))
        })
    }

    /// How many levels fit into `most`. Stops reading as soon as one does not,
    /// however large the folder is. The first one is always there.
    fn levels(&self, root: &Path, most: usize) -> usize {
        let mut level = vec![root.to_path_buf()];
        let mut count = 0;
        for depth in 0.. {
            let mut below = Vec::new();
            for folder in &level {
                for (name, is_dir, link) in Self::entries(folder) {
                    count += 1;
                    if count > most {
                        return depth.max(1);
                    }
                    if is_dir && (self.links || !link) {
                        below.push(folder.join(name));
                    }
                }
            }
            if below.is_empty() {
                break;
            }
            level = below;
        }
        usize::MAX
    }

    /// `None`: there are more than there may be.
    fn folder(&mut self, folder: &Path, levels: usize) -> Option<()> {
        let mut entries: Vec<_> = Self::entries(folder).collect();
        entries
            .sort_by_cached_key(|(name, is_dir, _)| (!is_dir, name.to_lowercase(), name.clone()));
        self.out.push('[');
        for (n, (name, is_dir, link)) in entries.into_iter().enumerate() {
            self.left = self.left.checked_sub(1)?;
            let path = folder.join(&name);
            if n > 0 {
                self.out.push(',');
            }
            self.out.push_str(&format!(
                r#"{{"name":{},"path":{},"is_dir":{is_dir}"#,
                Value::from(name),
                Value::from(path.to_string_lossy()),
            ));
            if is_dir {
                self.out.push_str(r#","children":"#);
                if link && !self.links {
                    self.out.push_str("[]");
                } else if levels > 1 {
                    self.folder(&path, levels - 1)?;
                } else {
                    self.cut = true;
                    self.out.push_str("[]");
                }
            }
            self.out.push('}');
        }
        self.out.push(']');
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Place;
    use super::*;

    fn tree(most: usize, root: &Path, links: bool) -> Value {
        let mut out = String::from("[1,");
        write_up_to(most, root, links, &mut out);
        serde_json::from_str::<Value>(&(out + "]")).unwrap()[1].take()
    }

    fn names(nodes: &Value) -> Vec<String> {
        let mut all = Vec::new();
        for node in nodes.as_array().unwrap() {
            let name = node["name"].as_str().unwrap();
            all.push(name.to_string());
            if !node["children"].is_null() {
                let below = names(&node["children"]).into_iter();
                all.extend(below.map(|below| format!("{name}/{below}")));
            }
        }
        all
    }

    #[test]
    fn a_large_folder_is_cut_off_at_the_same_depth_everywhere() {
        let place = Place::new("tree");
        for file in ["a/x/1", "a/x/2", "B/y/3", "z", "node_modules/p/i.js", "Q"] {
            place.with(file, "");
        }
        place.with("a/target", "a file may be called that");
        let all = tree(100, &place.0, true);
        let whole = [
            "a", "a/x", "a/x/1", "a/x/2", "a/target", "B", "B/y", "B/y/3", "Q", "z",
        ];
        assert_eq!(names(&all["nodes"]), whole);
        assert_eq!(all["truncated"], false);
        assert_eq!(tree(10, &place.0, true), all, "it just fits");
        let some = tree(9, &place.0, true);
        assert_eq!(
            names(&some["nodes"]),
            ["a", "a/x", "a/target", "B", "B/y", "Q", "z"]
        );
        assert_eq!(some["truncated"], true);
        // The first level is there even when it is too much.
        assert_eq!(
            names(&tree(2, &place.0, true)["nodes"]),
            ["a", "B", "Q", "z"]
        );

        std::os::unix::fs::symlink(place.0.join("a"), place.0.join("link")).unwrap();
        std::os::unix::fs::symlink(&place.0, place.0.join("a/x/round")).unwrap();
        let some = names(&tree(100, &place.0, false)["nodes"]);
        assert!(some.contains(&"link".into()) && !some.contains(&"link/x".into()));
        let round = tree(100, &place.0, true);
        assert_eq!(round["truncated"], true, "it has no end");
    }
}
