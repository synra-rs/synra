//! Transport the already validated tree once. Never expose bindings or file targets.
use super::MobileError;
use synra_host::{
    PluginPage,
    view::{Component, View},
};

#[derive(uniffi::Record)]
pub struct PanelTree {
    pub token: String,
    pub root: u32,
    pub nodes: Vec<Control>,
    pub sync_offer: Option<crate::SyncOffer>,
}

#[derive(uniffi::Record)]
pub struct Control {
    pub id: u32,
    pub kind: ControlKind,
}

#[derive(uniffi::Enum)]
pub enum ControlKind {
    Column { children: Vec<u32> },
    Grid { columns: u8, children: Vec<u32> },
    Text { value: String },
    Status { value: String },
    Button { label: String, enabled: bool },
    Field { label: String, max_bytes: u32 },
    File,
    GestureSurface { limit: u8 },
}

impl PanelTree {
    pub(super) fn project(
        page: &PluginPage,
        token: &str,
        sync_offer: Option<crate::SyncOffer>,
    ) -> Result<Self, MobileError> {
        let view = page
            .session()
            .and_then(|s| s.view())
            .ok_or(MobileError::Stale)?;
        let mut nodes = Vec::new();
        visit(view, view.root(), &mut nodes)?;
        Ok(Self {
            token: token.to_owned(),
            root: view.root(),
            nodes,
            sync_offer,
        })
    }
}

fn visit(view: &View, id: u32, nodes: &mut Vec<Control>) -> Result<(), MobileError> {
    let component = view.component(id).ok_or(MobileError::Page)?;
    let kind = match component {
        Component::Column(ids) => ControlKind::Column {
            children: ids.to_vec(),
        },
        Component::Grid { columns, children } => ControlKind::Grid {
            columns: *columns,
            children: children.to_vec(),
        },
        Component::Text(s) => ControlKind::Text {
            value: s.to_string(),
        },
        Component::Status(s) => ControlKind::Status {
            value: s.to_string(),
        },
        Component::Button { label, enabled, .. } => ControlKind::Button {
            label: label.to_string(),
            enabled: *enabled,
        },
        Component::EditText {
            label, max_bytes, ..
        } => ControlKind::Field {
            label: label.to_string(),
            max_bytes: *max_bytes,
        },
        Component::RequestFile { label, .. } => ControlKind::Button {
            label: label.to_string(),
            enabled: true,
        },
        Component::SelectFile { .. } => ControlKind::File,
        Component::GestureSurface { limit, .. } => ControlKind::GestureSurface { limit: *limit },
    };
    nodes.push(Control { id, kind });
    if let Component::Column(children) | Component::Grid { children, .. } = component {
        for &child in children {
            visit(view, child, nodes)?;
        }
    }
    Ok(())
}
