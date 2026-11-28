//! Options → Save to: each category's folder; the category registries published.

use super::*;

impl Settings {
    /// Options → Save to: the category's folder (its own choice, else `Downloads\<Category>`).
    pub fn category_dir(
        &self,
        cat: crate::model::Category,
        downloads: &std::path::Path,
    ) -> std::path::PathBuf {
        crate::model::category_folder(cat, downloads, &self.category_dirs)
    }

    /// Set (or forget, with `None`) the category's own folder.
    pub fn set_category_dir(&mut self, cat: crate::model::Category, dir: Option<String>) {
        if let crate::model::Category::Custom(id) = cat {
            if let Some(c) = self.custom_categories.iter_mut().find(|c| c.id == id)
                && c.folder != dir
            {
                c.folder = dir;
                crate::model::set_custom(&self.custom_categories);
            }
            return;
        }
        // Under the built-in's shipped name: a rename keeps its folder.
        let key = cat.key();
        self.category_dirs.retain(|(c, _)| *c != *key);
        if let Some(d) = dir {
            self.category_dirs.push((key.into_owned(), d));
        }
    }

    /// The folder just saved into becomes the category's, when it is another one (an unchanged
    /// folder stays "the default", following Downloads). True when the folder changed.
    pub fn keep_category_dir(
        &mut self,
        cat: crate::model::Category,
        dir: &std::path::Path,
        downloads: &std::path::Path,
    ) -> bool {
        if dir.as_os_str().is_empty() || dir == self.category_dir(cat, downloads) {
            return false;
        }
        self.set_category_dir(cat, Some(dir.display().to_string()));
        true
    }

    /// Both category registries (the user's and the built-in ones' edits) from these settings,
    /// for code that only has a `Category`.
    pub fn publish_categories(&self) {
        crate::model::set_custom(&self.custom_categories);
        crate::model::set_builtin(&self.builtin_categories);
    }
}
