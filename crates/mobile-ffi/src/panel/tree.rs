//! Transport the already validated tree once. Never expose bindings or file targets.
use super::MobileError;
use synra_host::{
    PluginPage, ViewRole, ViewSession,
    view::{Component, View},
};

#[derive(uniffi::Record)]
pub struct PanelTree {
    pub token: String,
    pub root: u32,
    pub shared_file_node: Option<u32>,
    pub nodes: Vec<Control>,
    pub sync_offer: Option<crate::SyncOffer>,
}

#[derive(uniffi::Record)]
pub struct Control {
    pub id: u32,
    pub kind: ControlKind,
    pub style: Option<ControlStyle>,
}

#[derive(uniffi::Enum)]
pub enum ControlStyle {
    Section,
    ItemList,
    Menu,
    Device,
    Action,
    Copy,
    Paste,
    Download,
    Upload,
    Feedback,
    Progress { percent: u8 },
}

impl From<ViewRole> for ControlStyle {
    fn from(role: ViewRole) -> Self {
        match role {
            ViewRole::Section => Self::Section,
            ViewRole::ItemList => Self::ItemList,
            ViewRole::Menu => Self::Menu,
            ViewRole::Device => Self::Device,
            ViewRole::Action => Self::Action,
            ViewRole::Copy => Self::Copy,
            ViewRole::Paste => Self::Paste,
            ViewRole::Download => Self::Download,
            ViewRole::Upload => Self::Upload,
            ViewRole::Feedback => Self::Feedback,
            ViewRole::Progress(percent) => Self::Progress { percent },
        }
    }
}

#[derive(uniffi::Enum)]
pub enum ControlKind {
    Column {
        children: Vec<u32>,
    },
    Grid {
        columns: u8,
        children: Vec<u32>,
    },
    Text {
        value: String,
    },
    Status {
        value: String,
    },
    Button {
        label: String,
        enabled: bool,
    },
    Navigation {
        back: bool,
        label: String,
        enabled: bool,
    },
    Field {
        label: String,
        max_bytes: u32,
    },
    File,
    GestureSurface {
        limit: u8,
    },
}

impl PanelTree {
    pub(super) fn project(
        page: &PluginPage,
        token: &str,
        sync_offer: Option<crate::SyncOffer>,
    ) -> Result<Self, MobileError> {
        let session = page.session().ok_or(MobileError::Stale)?;
        let view = session.view().ok_or(MobileError::Stale)?;
        let mut nodes = Vec::new();
        visit(session, view, view.root(), &mut nodes)?;
        Ok(Self {
            token: token.to_owned(),
            root: view.root(),
            shared_file_node: page.shared_file_binding().and_then(|binding| {
                let mut matching = nodes.iter().filter(|n| {
                    matches!(n.kind, ControlKind::File) && view.activation(n.id) == Some(binding)
                });
                let id = matching.next()?.id;
                matching.next().is_none().then_some(id)
            }),
            nodes,
            sync_offer,
        })
    }
}

fn visit(
    session: &ViewSession,
    view: &View,
    id: u32,
    nodes: &mut Vec<Control>,
) -> Result<(), MobileError> {
    let component = view.component(id).ok_or(MobileError::Page)?;
    let kind = match component {
        Component::Navigation {
            back,
            label,
            enabled,
            ..
        } => ControlKind::Navigation {
            back: *back,
            label: label.to_string(),
            enabled: *enabled,
        },
        Component::Progress(value) => ControlKind::Status {
            value: format!("{value}%"),
        },
        Component::Column(ids) | Component::Group { children: ids, .. } => ControlKind::Column {
            children: ids.to_vec(),
        },
        Component::Grid { columns, children } => ControlKind::Grid {
            columns: *columns,
            children: children.to_vec(),
        },
        Component::Text(s) | Component::Feedback(s) => ControlKind::Text {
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
    nodes.push(Control {
        id,
        kind,
        style: session.role(id).map(Into::into),
    });
    if let Component::Column(children)
    | Component::Group { children, .. }
    | Component::Grid { children, .. } = component
    {
        for &child in children {
            visit(session, view, child, nodes)?;
        }
    }
    Ok(())
}
