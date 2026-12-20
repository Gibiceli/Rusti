use crate::scene::Value;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockCategory {
    Events,
    Motion,
    Looks,
    Control,
    Sensing,
    Operators,
    Variables,
    Ui,
    Custom,
}

impl BlockCategory {
    pub const ALL: &'static [BlockCategory] = &[
        BlockCategory::Events,
        BlockCategory::Motion,
        BlockCategory::Looks,
        BlockCategory::Control,
        BlockCategory::Sensing,
        BlockCategory::Operators,
        BlockCategory::Variables,
        BlockCategory::Ui,
        BlockCategory::Custom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BlockCategory::Events => "Eventos",
            BlockCategory::Motion => "Movimiento",
            BlockCategory::Looks => "Apariencia",
            BlockCategory::Control => "Control",
            BlockCategory::Sensing => "Sensores",
            BlockCategory::Operators => "Operadores",
            BlockCategory::Variables => "Variables",
            BlockCategory::Ui => "UI / App",
            BlockCategory::Custom => "Bloques Custom",
        }
    }

    /// Minimalist, soft-on-the-eyes desaturated palette inspired by PenguinMod.
    pub fn soft_rgb(self) -> [u8; 3] {
        match self {
            BlockCategory::Events => [212, 163, 89],    // Soft Amber
            BlockCategory::Motion => [94, 149, 214],    // Slate Blue
            BlockCategory::Looks => [155, 126, 222],    // Soft Lavender
            BlockCategory::Control => [217, 138, 95],   // Warm Peach
            BlockCategory::Sensing => [82, 169, 184],   // Matte Teal
            BlockCategory::Operators => [99, 179, 123], // Sage Green
            BlockCategory::Variables => [212, 107, 122],// Soft Coral
            BlockCategory::Ui => [110, 146, 196],       // Cool Steel
            BlockCategory::Custom => [184, 107, 158],   // Muted Mauve
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropKind {
    X,
    Y,
    Rotation,
    ScaleX,
    ScaleY,
    Visible,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Neq,
    Lt,
    Lte,
    Gt,
    Gte,
    And,
    Or,
    Concat,
}

impl BinaryOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinaryOp::Add => "+",
            BinaryOp::Sub => "-",
            BinaryOp::Mul => "*",
            BinaryOp::Div => "/",
            BinaryOp::Mod => "%",
            BinaryOp::Eq => "==",
            BinaryOp::Neq => "!=",
            BinaryOp::Lt => "<",
            BinaryOp::Lte => "<=",
            BinaryOp::Gt => ">",
            BinaryOp::Gte => ">=",
            BinaryOp::And => "y",
            BinaryOp::Or => "o",
            BinaryOp::Concat => "unir",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnaryOp {
    Neg,
    Not,
    Abs,
    Round,
}

/// Expression (reporter block).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "expr", rename_all = "snake_case")]
pub enum Expr {
    Literal {
        value: Value,
    },
    Var {
        name: String,
    },
    GlobalVar {
        name: String,
    },
    SelfProp {
        prop: PropKind,
    },
    KeyDown {
        key: String,
    },
    MouseX,
    MouseY,
    MouseDown,
    DeltaTime,
    Timer,
    Touching {
        target: String,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Random {
        min: Box<Expr>,
        max: Box<Expr>,
    },
}

impl Expr {
    pub fn num(n: f64) -> Self {
        Self::Literal {
            value: Value::Number(n),
        }
    }

    pub fn text(s: impl Into<String>) -> Self {
        Self::Literal {
            value: Value::Text(s.into()),
        }
    }

    pub fn bool(b: bool) -> Self {
        Self::Literal {
            value: Value::Bool(b),
        }
    }

    pub fn summary(&self) -> String {
        match self {
            Expr::Literal { value } => value.as_text(),
            Expr::Var { name } => format!("var({})", name),
            Expr::GlobalVar { name } => format!("global({})", name),
            Expr::SelfProp { prop } => format!("self.{:?}", prop).to_lowercase(),
            Expr::KeyDown { key } => format!("tecla({})", key),
            Expr::MouseX => "raton.x".to_string(),
            Expr::MouseY => "raton.y".to_string(),
            Expr::MouseDown => "raton.clic".to_string(),
            Expr::DeltaTime => "dt".to_string(),
            Expr::Timer => "tiempo".to_string(),
            Expr::Touching { target } => format!("tocando({})", target),
            Expr::Binary { op, left, right } => {
                format!("({} {} {})", left.summary(), op.symbol(), right.summary())
            }
            Expr::Unary { op, operand } => format!("{:?}({})", op, operand.summary()),
            Expr::Random { min, max } => format!("azar({}..{})", min.summary(), max.summary()),
        }
    }
}

/// Hat block starting a stack of commands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "hat", rename_all = "snake_case")]
pub enum HatBlock {
    OnStart,
    OnUpdate,
    OnKeyPressed { key: String },
    OnClicked,
    OnMessage { name: String },
    OnCustom { name: String, params: Vec<String> },
}

impl HatBlock {
    pub fn category(&self) -> BlockCategory {
        match self {
            HatBlock::OnCustom { .. } => BlockCategory::Custom,
            _ => BlockCategory::Events,
        }
    }

    pub fn summary(&self) -> String {
        match self {
            HatBlock::OnStart => "Al iniciar escena".to_string(),
            HatBlock::OnUpdate => "Cada fotograma (Update)".to_string(),
            HatBlock::OnKeyPressed { key } => format!("Al pulsar tecla [{}]", key),
            HatBlock::OnClicked => "Al hacer clic en este objeto".to_string(),
            HatBlock::OnMessage { name } => format!("Al recibir mensaje [{}]", name),
            HatBlock::OnCustom { name, params } => {
                if params.is_empty() {
                    format!("Definir bloque [{}]", name)
                } else {
                    format!("Definir bloque [{}] ({})", name, params.join(", "))
                }
            }
        }
    }
}

/// Executable statement block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum BlockKind {
    // Motion
    MoveBy {
        dx: Expr,
        dy: Expr,
    },
    SetPosition {
        x: Expr,
        y: Expr,
    },
    RotateBy {
        degrees: Expr,
    },
    SetRotation {
        degrees: Expr,
    },
    MoveForward {
        steps: Expr,
    },
    BounceOnEdge,

    // Looks & UI
    SetVisible {
        visible: Expr,
    },
    SetColor {
        r: u8,
        g: u8,
        b: u8,
        #[serde(default = "default_255")]
        a: u8,
    },
    SetText {
        text: Expr,
    },
    SetScale {
        sx: Expr,
        sy: Expr,
    },
    Log {
        message: Expr,
    },

    // Control
    If {
        condition: Expr,
        #[serde(default)]
        then_blocks: Vec<BlockNode>,
        #[serde(default)]
        else_blocks: Vec<BlockNode>,
    },
    Repeat {
        times: Expr,
        #[serde(default)]
        body: Vec<BlockNode>,
    },
    Broadcast {
        message: String,
    },
    LoadScene {
        scene: String,
    },
    CallCustom {
        name: String,
        #[serde(default)]
        args: Vec<Expr>,
    },
    StopScript,

    // Variables
    SetVar {
        name: String,
        value: Expr,
        #[serde(default)]
        global: bool,
    },
    ChangeVar {
        name: String,
        delta: Expr,
        #[serde(default)]
        global: bool,
    },
}

fn default_255() -> u8 {
    255
}

impl BlockKind {
    pub fn category(&self) -> BlockCategory {
        match self {
            BlockKind::MoveBy { .. }
            | BlockKind::SetPosition { .. }
            | BlockKind::RotateBy { .. }
            | BlockKind::SetRotation { .. }
            | BlockKind::MoveForward { .. }
            | BlockKind::BounceOnEdge => BlockCategory::Motion,

            BlockKind::SetVisible { .. }
            | BlockKind::SetColor { .. }
            | BlockKind::SetScale { .. }
            | BlockKind::Log { .. } => BlockCategory::Looks,

            BlockKind::SetText { .. } => BlockCategory::Ui,

            BlockKind::If { .. }
            | BlockKind::Repeat { .. }
            | BlockKind::Broadcast { .. }
            | BlockKind::LoadScene { .. }
            | BlockKind::StopScript => BlockCategory::Control,

            BlockKind::CallCustom { .. } => BlockCategory::Custom,

            BlockKind::SetVar { .. } | BlockKind::ChangeVar { .. } => BlockCategory::Variables,
        }
    }

    pub fn summary(&self) -> String {
        match self {
            BlockKind::MoveBy { dx, dy } => {
                format!("Mover X: {}  Y: {}", dx.summary(), dy.summary())
            }
            BlockKind::SetPosition { x, y } => {
                format!("Ir a X: {}  Y: {}", x.summary(), y.summary())
            }
            BlockKind::RotateBy { degrees } => format!("Girar {}°", degrees.summary()),
            BlockKind::SetRotation { degrees } => format!("Apuntar a {}°", degrees.summary()),
            BlockKind::MoveForward { steps } => format!("Avanzar {} pasos", steps.summary()),
            BlockKind::BounceOnEdge => "Rebotar si toca borde".to_string(),
            BlockKind::SetVisible { visible } => format!("Visible = {}", visible.summary()),
            BlockKind::SetColor { r, g, b, .. } => format!("Color rgb({}, {}, {})", r, g, b),
            BlockKind::SetText { text } => format!("Fijar texto a {}", text.summary()),
            BlockKind::SetScale { sx, sy } => {
                format!("Escala X: {}  Y: {}", sx.summary(), sy.summary())
            }
            BlockKind::Log { message } => format!("Consola: {}", message.summary()),
            BlockKind::If { condition, .. } => format!("Si {} entonces", condition.summary()),
            BlockKind::Repeat { times, .. } => format!("Repetir {} veces", times.summary()),
            BlockKind::Broadcast { message } => format!("Enviar mensaje [{}]", message),
            BlockKind::LoadScene { scene } => format!("Cargar escena [{}]", scene),
            BlockKind::CallCustom { name, args } => {
                let a: Vec<String> = args.iter().map(|e| e.summary()).collect();
                format!("Llamar [{}]({})", name, a.join(", "))
            }
            BlockKind::StopScript => "Detener script".to_string(),
            BlockKind::SetVar {
                name,
                value,
                global,
            } => {
                let scope = if *global { "global" } else { "local" };
                format!("Fijar {} [{}] = {}", scope, name, value.summary())
            }
            BlockKind::ChangeVar {
                name,
                delta,
                global,
            } => {
                let scope = if *global { "global" } else { "local" };
                format!("Sumar {} a {} [{}]", delta.summary(), scope, name)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlockNode {
    pub id: String,
    #[serde(flatten)]
    pub kind: BlockKind,
}

impl BlockNode {
    pub fn new(kind: BlockKind) -> Self {
        Self {
            id: Uuid::new_v4().to_string()[..8].to_string(),
            kind,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlockStack {
    pub id: String,
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    pub hat: HatBlock,
    #[serde(default)]
    pub blocks: Vec<BlockNode>,
}

impl BlockStack {
    pub fn new(hat: HatBlock, x: f32, y: f32) -> Self {
        Self {
            id: Uuid::new_v4().to_string()[..8].to_string(),
            x,
            y,
            hat,
            blocks: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomBlockDef {
    pub name: String,
    #[serde(default)]
    pub params: Vec<String>,
    #[serde(default)]
    pub description: String,
}

/// All block stacks belonging to one object (`scripts/<object_id>.blocks.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScriptFile {
    pub object_id: String,
    #[serde(default)]
    pub custom_blocks: Vec<CustomBlockDef>,
    #[serde(default)]
    pub stacks: Vec<BlockStack>,
}

impl ScriptFile {
    pub fn empty(object_id: impl Into<String>) -> Self {
        Self {
            object_id: object_id.into(),
            custom_blocks: Vec::new(),
            stacks: Vec::new(),
        }
    }
}

