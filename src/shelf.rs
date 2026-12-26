use std::path::{Path, PathBuf};

use objc2::rc::Retained;
use objc2_app_kit::{NSImage, NSWorkspace};
use objc2_foundation::{
    NSArray, NSData, NSFileManager, NSString, NSURL, NSURLBookmarkCreationOptions,
    NSURLBookmarkResolutionOptions, NSUserDefaults, ns_string,
};

pub struct Item {
    pub url: Retained<NSURL>,
    pub path: PathBuf,
    pub icon: Retained<NSImage>,
    pub previewed: bool,
    bookmark: Retained<NSData>,
}

impl Item {
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }

    fn new(url: Retained<NSURL>, bookmark: Retained<NSData>) -> Option<Item> {
        let path = PathBuf::from(url.path()?.to_string());
        let icon = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(path.to_str()?));
        Some(Item {
            url,
            path,
            icon,
            previewed: false,
            bookmark,
        })
    }
}

#[derive(Default)]
pub struct Shelf {
    pub items: Vec<Item>,
    missing: Vec<Retained<NSData>>,
}

impl Shelf {
    pub fn load() -> Shelf {
        let mut shelf = Shelf::default();
        let Some(saved) = NSUserDefaults::standardUserDefaults().arrayForKey(ns_string!("shelf"))
        else {
            return shelf;
        };
        for bookmark in saved
            .iter()
            .filter_map(|value| value.downcast::<NSData>().ok())
        {
            let url = unsafe {
                NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
                    &bookmark,
                    NSURLBookmarkResolutionOptions::WithoutUI
                        | NSURLBookmarkResolutionOptions::WithoutMounting,
                    None,
                    std::ptr::null_mut(),
                )
            };
            match url.ok().and_then(|url| Item::new(url, bookmark.clone())) {
                Some(item) => shelf.items.push(item),
                None => shelf.missing.push(bookmark),
            }
        }
        shelf
    }

    fn save(&self) {
        let bookmarks: Vec<_> = self
            .items
            .iter()
            .map(|item| item.bookmark.clone())
            .chain(self.missing.iter().cloned())
            .collect();
        let bookmarks = NSArray::from_retained_slice(&bookmarks);
        unsafe {
            NSUserDefaults::standardUserDefaults()
                .setObject_forKey(Some(&bookmarks), ns_string!("shelf"));
        }
    }

    pub fn add(&mut self, url: &NSURL) -> bool {
        let Ok(bookmark) = url
            .bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
                NSURLBookmarkCreationOptions(0),
                None,
                None,
            )
        else {
            return false;
        };
        let Some(item) = url.filePathURL().and_then(|url| Item::new(url, bookmark)) else {
            return false;
        };
        self.items.retain(|old| old.path != item.path);
        self.items.insert(0, item);
        self.save();
        true
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.items.len() {
            discard(&self.items.remove(index));
            self.save();
        }
    }

    pub fn clear(&mut self) {
        self.items.drain(..).for_each(|item| discard(&item));
        self.missing.clear();
        self.save();
    }

    pub fn reload(&mut self) {
        let old = std::mem::replace(self, Shelf::load());
        for item in &mut self.items {
            if let Some(known) = old.items.iter().find(|known| known.path == item.path) {
                item.icon = known.icon.clone();
                item.previewed = known.previewed;
            }
        }
    }
}

fn discard(item: &Item) {
    if owned(&item.path) {
        let _ =
            NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&item.url, None);
    }
}

fn owned(path: &Path) -> bool {
    path.starts_with(received_folder())
}

pub fn received_folder() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
        .join("Library/Application Support/Skerry/Received")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_received_copies_are_ever_trashed() {
        assert!(owned(&received_folder().join("photo.png")));
        assert!(!owned(Path::new("/Users/someone/Desktop/photo.png")));
    }

    #[test]
    fn follows_a_renamed_file_and_never_deletes_the_original() {
        let folder = std::env::temp_dir().join(format!("skerry-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (before, after) = (folder.join("a.txt"), folder.join("b.txt"));
        std::fs::write(&before, "x").unwrap();
        let mut shelf = Shelf::default();
        let url = NSURL::fileURLWithPath(&NSString::from_str(before.to_str().unwrap()));
        assert!(shelf.add(&url) && shelf.add(&url));
        assert_eq!(shelf.items.len(), 1);
        std::fs::rename(&before, &after).unwrap();
        let loaded = Shelf::load();
        assert_eq!(loaded.items[0].name(), "b.txt");
        shelf.remove(0);
        assert!(after.exists());
        assert!(Shelf::load().items.is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
