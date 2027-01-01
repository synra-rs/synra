//! Provider URIs never leave Android. GPUI consumes each grant at most once.
use std::{path::PathBuf, sync::Arc};
use synra_android::handoff::{Import, Intent};

#[uniffi::export(callback_interface)]
pub trait Documents: Send + Sync {
    fn copy_document(&self, index: u8) -> Option<String>;
}

#[uniffi::export]
pub fn incoming_link(link: String) -> bool {
    synra_android::requests().send(vec![if link.is_empty() {
        Intent::Invalid
    } else {
        Intent::Link(link)
    }])
}

#[uniffi::export]
pub fn incoming_text(text: String) -> bool {
    synra_android::requests().send(vec![Intent::Text(text)])
}

#[uniffi::export]
pub fn incoming_documents(documents: Box<dyn Documents>, count: u8, install: bool) -> bool {
    if !(1..=8).contains(&count) {
        return false;
    }
    let docs = Arc::<dyn Documents>::from(documents);
    let requests = (0..count)
        .map(|index| {
            let docs = docs.clone();
            let copy: Import = Box::new(move || docs.copy_document(index).map(PathBuf::from));
            if install {
                Intent::Install(copy)
            } else {
                Intent::Share(copy)
            }
        })
        .collect();
    synra_android::requests().send(requests)
}
