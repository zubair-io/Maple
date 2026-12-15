//! The sidebar's folder tree: the folders the user added at the top, each one's
//! subfolders listed the first time it opens, the way the Apple app's FolderTreeRow does.
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub path: PathBuf,
    pub name: String,
    pub depth: usize,
    pub expanded: bool,
    /// False only once a listing found no subfolders: until then the chevron shows.
    pub may_have_children: bool,
}

#[derive(Default)]
pub struct FolderTree {
    roots: Vec<PathBuf>,
    expanded: HashSet<PathBuf>,
    children: HashMap<PathBuf, Vec<PathBuf>>,
    pub section_open: bool,
}

/// Immediate subfolders, skipping hidden ones, sorted by name.
pub fn subfolders(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.path())
        .filter(|path| !display_name(path).starts_with('.'))
        .collect();
    found.sort_by_key(|path| display_name(path).to_lowercase());
    found
}

fn display_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

impl FolderTree {
    pub fn with_roots(roots: Vec<PathBuf>) -> Self {
        Self {
            roots,
            section_open: true,
            ..Self::default()
        }
    }

    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    /// Adds `folder` as a top-level folder unless it already sits inside one.
    /// True when the list of roots changed.
    pub fn add_root(&mut self, folder: &Path) -> bool {
        if self.roots.iter().any(|root| folder.starts_with(root)) {
            return false;
        }
        self.roots.push(folder.to_path_buf());
        true
    }

    pub fn is_expanded(&self, folder: &Path) -> bool {
        self.expanded.contains(folder)
    }

    /// Folders that need listing before `folder` can show its children.
    pub fn expand(&mut self, folder: &Path) -> Option<PathBuf> {
        self.expanded.insert(folder.to_path_buf());
        (!self.children.contains_key(folder)).then(|| folder.to_path_buf())
    }

    pub fn collapse(&mut self, folder: &Path) {
        self.expanded.remove(folder);
    }

    pub fn listed(&mut self, folder: PathBuf, children: Vec<PathBuf>) {
        self.children.insert(folder, children);
    }

    /// Opens every folder between a root and `folder`, so the selected row is in view.
    /// Returns the ones that still need listing.
    pub fn reveal(&mut self, folder: &Path) -> Vec<PathBuf> {
        let Some(root) = self.roots.iter().find(|root| folder.starts_with(root)) else {
            return Vec::new();
        };
        let root = root.clone();
        folder
            .ancestors()
            .skip(1)
            .take_while(|ancestor| ancestor.starts_with(&root))
            .collect::<Vec<_>>()
            .into_iter()
            .filter_map(|ancestor| self.expand(ancestor))
            .collect()
    }

    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for root in &self.roots {
            self.push_rows(root, 0, &mut rows);
        }
        rows
    }

    fn push_rows(&self, folder: &Path, depth: usize, rows: &mut Vec<Row>) {
        let expanded = self.expanded.contains(folder);
        let children = self.children.get(folder);
        rows.push(Row {
            path: folder.to_path_buf(),
            name: display_name(folder),
            depth,
            expanded,
            may_have_children: children.is_none_or(|children| !children.is_empty()),
        });
        if let (true, Some(children)) = (expanded, children) {
            for child in children {
                self.push_rows(child, depth + 1, rows);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree_on_disk(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("maple-folders-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for folder in ["b-shoot/raw", "A-trip", ".hidden"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        fs::write(root.join("photo.dng"), b"").unwrap();
        root
    }

    #[test]
    fn subfolders_skip_files_and_hidden_folders_and_sort_by_name() {
        let root = tree_on_disk("list");
        let names: Vec<String> = subfolders(&root)
            .iter()
            .map(|path| display_name(path))
            .collect();
        assert_eq!(names, ["A-trip", "b-shoot"]);
    }

    #[test]
    fn rows_show_children_only_when_expanded_and_listed() {
        let root = tree_on_disk("rows");
        let mut tree = FolderTree::with_roots(vec![root.clone()]);
        assert_eq!(tree.rows().len(), 1);
        assert!(tree.rows()[0].may_have_children);
        let to_list = tree.expand(&root).unwrap();
        tree.listed(to_list.clone(), subfolders(&to_list));
        let rows = tree.rows();
        assert_eq!(rows.len(), 3);
        assert_eq!((rows[1].name.as_str(), rows[1].depth), ("A-trip", 1));
        let trip = rows[1].path.clone();
        let to_list = tree.expand(&trip).unwrap();
        tree.listed(to_list, Vec::new());
        assert!(!tree.rows()[1].may_have_children);
        tree.collapse(&root);
        assert_eq!(tree.rows().len(), 1);
    }

    #[test]
    fn reveal_opens_the_ancestors_inside_the_root_only() {
        let root = tree_on_disk("reveal");
        let mut tree = FolderTree::with_roots(vec![root.clone()]);
        let deep = root.join("b-shoot/raw");
        let to_list = tree.reveal(&deep);
        assert_eq!(to_list, [root.join("b-shoot"), root.clone()]);
        assert!(tree.is_expanded(&root) && !tree.is_expanded(&deep));
        assert!(tree.reveal(Path::new("/elsewhere")).is_empty());
    }

    #[test]
    fn a_folder_inside_a_root_is_not_added_again() {
        let mut tree = FolderTree::with_roots(vec![PathBuf::from("/photos")]);
        assert!(!tree.add_root(Path::new("/photos/2025")));
        assert!(tree.add_root(Path::new("/other")));
        assert_eq!(tree.roots().len(), 2);
    }
}
