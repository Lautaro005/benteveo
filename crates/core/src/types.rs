use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn center(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn intersect(&self, o: &Rect) -> Rect {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        let w = (self.x + self.w).min(o.x + o.w) - x;
        let h = (self.y + self.h).min(o.y + o.h) - y;
        Rect { x, y, w: w.max(0.0), h: h.max(0.0) }
    }
    pub fn is_empty(&self) -> bool {
        self.w < 1.0 || self.h < 1.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Button,
    Field,
    Textarea,
    Password,
    Row,
    File,
    Link,
    Checkbox,
    Popup,
    Menu,
    Tab,
    Slider,
    Text,
    Heading,
    Image,
    /// Texto leído de la imagen, cuando el árbol no alcanza.
    Seen,
    /// Un lugar que un modelo encontró en la imagen: el sistema no dice qué es.
    Spot,
}

impl Role {
    pub fn word(self) -> &'static str {
        match self {
            Role::Button => "button",
            Role::Field => "field",
            Role::Textarea => "textarea",
            Role::Password => "password",
            Role::Row => "row",
            Role::File => "file",
            Role::Link => "link",
            Role::Checkbox => "checkbox",
            Role::Popup => "popup",
            Role::Menu => "menuitem",
            Role::Tab => "tab",
            Role::Slider => "slider",
            Role::Text => "text",
            Role::Heading => "heading",
            Role::Image => "image",
            Role::Seen => "label",
            Role::Spot => "spot",
        }
    }
    pub fn actionable(self) -> bool {
        !matches!(self, Role::Text | Role::Heading | Role::Image)
    }
    pub fn editable(self) -> bool {
        matches!(self, Role::Field | Role::Textarea)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Element {
    /// Número que ve el modelo.
    pub n: u32,
    /// Lugar en la lectura de la ventana, si no es `n`.
    #[serde(default, skip_serializing)]
    pub at: u32,
    pub role: Role,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    pub rect: Rect,
    #[serde(default)]
    pub selected: bool,
    #[serde(default)]
    pub focused: bool,
    #[serde(default)]
    pub disabled: bool,
}

impl Element {
    pub fn place(&self) -> u32 {
        if self.at > 0 { self.at } else { self.n }
    }
}

/// Una opción de los menús de la app, que se puede usar sin abrir el menú.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Command {
    pub n: u32,
    pub name: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Snapshot {
    /// Identifica la lectura: un número de elemento solo vale para la suya.
    pub id: u64,
    pub app: String,
    pub bundle: String,
    pub pid: i32,
    pub window: String,
    pub frame: Rect,
    #[serde(default)]
    pub url: Option<String>,
    pub elements: Vec<Element>,
    /// Opciones de menú de la app. Cambian poco: van al comienzo del pedido, que queda en caché.
    #[serde(default)]
    pub commands: Vec<Command>,
    /// Hay más elementos de los que entraron en la lista.
    pub truncated: bool,
    pub read_ms: f64,
}

impl Snapshot {
    pub fn get(&self, n: u32) -> Option<&Element> {
        self.elements.iter().find(|e| e.n == n)
    }
    pub fn command(&self, n: u32) -> Option<&Command> {
        self.commands.iter().find(|c| c.n == n)
    }
    pub fn focused(&self) -> Option<&Element> {
        self.elements.iter().find(|e| e.focused)
    }
    /// El árbol no alcanza para trabajar: conviene mirar la imagen.
    pub fn poor(&self) -> bool {
        self.elements.iter().filter(|e| e.role.actionable()).count() < 4
    }
    /// Casi nada de lo que se ve lo describe el sistema: un lienzo, un juego, íconos sin nombre.
    pub fn sparse(&self) -> bool {
        self.elements.iter().filter(|e| e.role.actionable() && e.role != Role::Seen).count() < 4
    }
    /// Huella de lo visible, para saber si algo cambió.
    pub fn fingerprint(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (&self.bundle, &self.window, &self.url, self.elements.len()).hash(&mut h);
        for e in &self.elements {
            (e.role, &e.name, &e.value, e.selected, e.focused, e.disabled).hash(&mut h);
        }
        h.finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scroll {
    Up,
    Down,
}

/// Lo que puede pedir el modelo. No hay más acciones que estas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Click(u32),
    Double(u32),
    Menu(u32),
    /// `over` reemplaza lo que Benteveo ya escribió ahí; si no, sigue a continuación.
    Type {
        text: String,
        into: Option<u32>,
        enter: bool,
        #[serde(default)]
        over: bool,
    },
    Key(String),
    Open(String),
    Url(String),
    Scroll(Scroll),
    /// Tocar algo que se ve en la imagen y no está en la lista.
    Find(String),
    Point(u32),
    Volume(VolumeCmd),
    Quit(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VolumeCmd {
    Up,
    Down,
    Mute,
    Unmute,
    Set(u8),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub steps: Vec<Action>,
    pub done: bool,
    pub say: Option<String>,
}

/// Una app instalada.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppRef {
    pub name: String,
    pub bundle: String,
    pub path: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Lo hace por el usuario.
    Do,
    /// Le marca dónde tocar, sin tocar nada.
    Guide,
}
