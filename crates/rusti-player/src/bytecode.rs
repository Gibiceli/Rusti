use serde::ser::SerializeMap;
use serde::{Serialize, Serializer};
use serde_json::Value;
use std::collections::HashMap;
use std::ops::Index;
use std::sync::Arc;

/// Índice denso en `VarStore::values` para acceso O(1) sin hashing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VarSlot(pub usize);

/// Índice de nodo de expresión dentro de `CompiledScript::exprs`.
pub type ExprId = u32;

/// Tabla compartida `name <-> VarSlot` que indexa variables sin duplicar valores.
#[derive(Debug, Clone, Default)]
pub struct VarTable {
    names: Vec<String>,
    name_to_slot: HashMap<String, VarSlot>,
}

impl VarTable {
    pub fn new() -> Self { Self::default() }

    pub fn intern(&mut self, name: &str) -> VarSlot {
        if let Some(&slot) = self.name_to_slot.get(name) { return slot; }
        let slot = VarSlot(self.names.len());
        self.names.push(name.to_string());
        self.name_to_slot.insert(name.to_string(), slot);
        slot
    }

    #[inline] pub fn slot_of(&self, name: &str) -> Option<VarSlot> { self.name_to_slot.get(name).copied() }
    #[inline] pub fn name_of(&self, slot: VarSlot) -> Option<&str> { self.names.get(slot.0).map(String::as_str) }
    #[inline] pub fn len(&self) -> usize { self.names.len() }
    #[inline] pub fn is_empty(&self) -> bool { self.names.is_empty() }
    pub fn names(&self) -> &[String] { &self.names }
}

/// Almacenamiento único de variables: valores densos en `Vec<Value>` + tabla compartida `name -> slot`.
/// Nunca mantiene un `HashMap<String, Value>` paralelo duplicado.
#[derive(Debug, Clone, Default)]
pub struct VarStore {
    values: Vec<Value>,
    present: Vec<bool>,
    table: Arc<VarTable>,
}

impl VarStore {
    pub fn new() -> Self { Self::default() }

    pub fn with_table(table: Arc<VarTable>) -> Self {
        let n = table.len();
        Self { values: vec![Value::Null; n], present: vec![false; n], table }
    }

    pub fn from_map_with_table(map: &HashMap<String, Value>, table: Arc<VarTable>) -> Self {
        let mut store = Self::with_table(table);
        for (k, v) in map { store.set_by_name(k, v.clone()); }
        store
    }

    #[inline] pub fn table(&self) -> &Arc<VarTable> { &self.table }

    /// Reasocia el almacén a una nueva tabla compartida preservando todos los valores existentes.
    pub fn rebind_table(&mut self, new_table: Arc<VarTable>) {
        if Arc::ptr_eq(&self.table, &new_table) {
            let n = self.table.len();
            if self.values.len() < n {
                self.values.resize(n, Value::Null);
                self.present.resize(n, false);
            }
            return;
        }
        let mut next = Self::with_table(new_table);
        for (idx, is_set) in self.present.iter().copied().enumerate() {
            if is_set {
                if let Some(name) = self.table.name_of(VarSlot(idx)) {
                    let val = std::mem::replace(&mut self.values[idx], Value::Null);
                    next.set_by_name(name, val);
                }
            }
        }
        *self = next;
    }

    /// Copia en sitio el contenido de otro `VarStore` reutilizando buffers si es posible.
    pub fn copy_from(&mut self, other: &Self) {
        if !Arc::ptr_eq(&self.table, &other.table) { self.table = Arc::clone(&other.table); }
        self.values.clear(); self.values.extend_from_slice(&other.values);
        self.present.clear(); self.present.extend_from_slice(&other.present);
    }

    #[inline]
    pub fn get_slot(&self, slot: VarSlot) -> Option<&Value> {
        if self.present.get(slot.0).copied().unwrap_or(false) { self.values.get(slot.0) } else { None }
    }

    #[inline]
    pub fn get_slot_f64(&self, slot: VarSlot) -> f64 {
        let Some(v) = self.get_slot(slot) else { return 0.0 };
        match v {
            Value::Number(n) => n.as_f64().unwrap_or(0.0),
            Value::String(s) => s.trim().parse::<f64>().unwrap_or(0.0),
            Value::Bool(b) => if *b { 1.0 } else { 0.0 },
            _ => 0.0,
        }
    }

    #[inline]
    pub fn set_slot(&mut self, slot: VarSlot, value: Value) {
        let idx = slot.0;
        if idx >= self.values.len() {
            self.values.resize(idx + 1, Value::Null);
            self.present.resize(idx + 1, false);
        }
        self.values[idx] = value;
        self.present[idx] = true;
    }

    #[inline]
    pub fn change_slot_f64(&mut self, slot: VarSlot, delta: f64) {
        let next = self.get_slot_f64(slot) + delta;
        self.set_slot(slot, serde_json::json!(next));
    }

    #[inline]
    pub fn get_by_name(&self, name: &str) -> Option<&Value> {
        self.get_slot(self.table.slot_of(name)?)
    }

    /// Escribe por nombre registrando automáticamente el slot si la variable es dinámica.
    pub fn set_by_name(&mut self, name: &str, value: Value) -> VarSlot {
        let slot = self.table.slot_of(name).unwrap_or_else(|| Arc::make_mut(&mut self.table).intern(name));
        self.set_slot(slot, value);
        slot
    }

    #[inline] pub fn get(&self, name: &str) -> Option<&Value> { self.get_by_name(name) }

    pub fn insert(&mut self, name: String, value: Value) -> Option<Value> {
        let slot = self.table.slot_of(&name).unwrap_or_else(|| Arc::make_mut(&mut self.table).intern(&name));
        let prev = if self.present.get(slot.0).copied().unwrap_or(false) { self.values.get(slot.0).cloned() } else { None };
        self.set_slot(slot, value);
        prev
    }

    pub fn remove(&mut self, name: &str) -> Option<Value> {
        let slot = self.table.slot_of(name)?;
        if !self.present.get(slot.0).copied().unwrap_or(false) { return None; }
        self.present[slot.0] = false;
        Some(std::mem::replace(&mut self.values[slot.0], Value::Null))
    }

    #[inline]
    pub fn contains_key(&self, name: &str) -> bool {
        self.table.slot_of(name).is_some_and(|s| self.present.get(s.0).copied().unwrap_or(false))
    }

    pub fn clear(&mut self) { self.present.fill(false); self.values.fill(Value::Null); }
    pub fn len(&self) -> usize { self.present.iter().filter(|&&p| p).count() }
    pub fn is_empty(&self) -> bool { !self.present.iter().any(|&p| p) }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &Value)> {
        self.present.iter().enumerate().filter_map(|(i, &p)| {
            if p { Some((self.table.names.get(i)?, self.values.get(i)?)) } else { None }
        })
    }

    pub fn keys(&self) -> impl Iterator<Item = &String> { self.iter().map(|(k, _)| k) }
}

impl From<HashMap<String, Value>> for VarStore {
    fn from(map: HashMap<String, Value>) -> Self {
        let mut table = VarTable::new();
        let mut names: Vec<String> = map.keys().cloned().collect();
        names.sort();
        for n in &names { table.intern(n); }
        Self::from_map_with_table(&map, Arc::new(table))
    }
}

impl Index<&str> for VarStore {
    type Output = Value;
    fn index(&self, name: &str) -> &Self::Output {
        self.get_by_name(name).unwrap_or_else(|| panic!("Variable '{}' no existe en VarStore", name))
    }
}

impl PartialEq for VarStore {
    fn eq(&self, other: &Self) -> bool {
        if Arc::ptr_eq(&self.table, &other.table) {
            let max_len = self.present.len().max(other.present.len());
            return (0..max_len).all(|i| {
                let pa = self.present.get(i).copied().unwrap_or(false);
                let pb = other.present.get(i).copied().unwrap_or(false);
                pa == pb && (!pa || self.values.get(i) == other.values.get(i))
            });
        }
        self.len() == other.len() && self.iter().all(|(k, v)| other.get_by_name(k) == Some(v))
    }
}
impl Eq for VarStore {}

impl Serialize for VarStore {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.len()))?;
        for (k, v) in self.iter() { map.serialize_entry(k, v)?; }
        map.end()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MathOp { Abs, Floor, Ceiling, Sqrt, Sin, Cos, Tan, Round }

/// Nodo de expresión pre-compilado almacenado en un `Vec<ExprOp>` plano.
#[derive(Debug, Clone, PartialEq)]
pub enum ExprOp {
    ConstNum(f64), ConstBool(bool), ConstStr(String),
    Add(ExprId, ExprId), Sub(ExprId, ExprId), Mul(ExprId, ExprId), Div(ExprId, ExprId), Mod(ExprId, ExprId),
    Lt(ExprId, ExprId), Gt(ExprId, ExprId), Lte(ExprId, ExprId), Gte(ExprId, ExprId), Eq(ExprId, ExprId), Neq(ExprId, ExprId),
    And(ExprId, ExprId), Or(ExprId, ExprId), Not(ExprId),
    Join(ExprId, ExprId), LetterOf(ExprId, ExprId), StrLen(ExprId),
    Random(ExprId, ExprId), Math(MathOp, ExprId),
    XPos, YPos, Direction, Size, Alpha, ScaleX, ScaleY, MyId,
    GetGlobalVar(VarSlot), GetLocalVar(VarSlot),
    MapGet(ExprId, ExprId), ObjectVar { target: ExprId, name: ExprId },
    KeyPressedConst(String), KeyPressed(ExprId),
    KeyJustPressedConst(String), KeyJustPressed(ExprId), KeyJustReleased(ExprId),
    MouseX, MouseY, MouseJustPressed, MouseJustReleased, GuiMouseX, GuiMouseY, GuiWidth, GuiHeight, Timer, TouchingEdge,
    RoomCurrent, RoomWidth, RoomHeight, GetAntialiasing,
    FallbackBlock(Arc<crate::project::BlockDef>),
}

/// Instrucciones de bytecode con saltos por `pc: usize` y slots densos de variables.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    Jump(usize), JumpIfFalse(ExprId, usize),
    RepeatInit { count: ExprId, end_pc: usize },
    RepeatNext { body_pc: usize, yield_in_loop: bool },
    Yield, Wait(ExprId), WaitUntil(ExprId),
    EnterWarp, ExitWarp,
    StopThisScript, StopOtherScripts, StopAll,
    SetX(ExprId), ChangeX(ExprId), SetY(ExprId), ChangeY(ExprId), GoToXY(ExprId, ExprId),
    MoveSteps(ExprId), SetDirection(ExprId), PointInDirection(ExprId), TurnRight(ExprId), TurnLeft(ExprId),
    IfOnEdgeBounce,
    SetGlobalVar(VarSlot, ExprId), ChangeGlobalVar(VarSlot, ExprId),
    SetLocalVar(VarSlot, ExprId), ChangeLocalVar(VarSlot, ExprId),
    Show, Hide, SetSize(ExprId),
    SwitchCostumeIdx(usize), SwitchCostumeExpr(ExprId), NextCostume,
    SetAlpha(ExprId), SetScaleXY(ExprId, ExprId),
    CreateInstanceIdx { tpl_idx: usize, x: ExprId, y: ExprId },
    DestroySelf,
    MapSet(ExprId, ExprId, ExprId),
    InstanceSetVar { name: ExprId, target: ExprId, val: ExprId },
    RoomGoto(ExprId), RoomRestart, SetAntialiasing(ExprId),
    FallbackBlock { block: Arc<crate::project::BlockDef> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptKind { GreenFlag, OnCreate, OnStep, OnDestroy, OnDrawGui, Broadcast(String) }

#[derive(Debug, Clone)]
pub struct CompiledScript {
    pub hat_id: String,
    pub first_block_id: String,
    pub kind: ScriptKind,
    pub ops: Vec<Op>,
    pub exprs: Vec<ExprOp>,
    pub fallback_only: bool,
    pub max_warp_depth: u16,
}

#[derive(Debug, Clone, Default)]
pub struct CompiledTemplate {
    pub local_table: Arc<VarTable>,
    pub scripts: Vec<CompiledScript>,
    pub green_flag: Vec<usize>,
    pub on_create: Vec<usize>,
    pub on_step: Vec<usize>,
    pub on_destroy: Vec<usize>,
    pub on_draw_gui: Vec<usize>,
    pub broadcasts: HashMap<String, Vec<usize>>,
}

#[derive(Debug, Clone, Default)]
pub struct CompiledProgram {
    pub global_table: Arc<VarTable>,
    pub templates: Vec<CompiledTemplate>,
    pub has_any_on_step: bool,
    pub has_any_draw_gui: bool,
    pub generation: u64,
}

pub(crate) fn script_requires_fallback(blocks: &HashMap<String, crate::project::BlockDef>, start_id: &str) -> bool {
    let (mut stack, mut seen) = (vec![start_id.to_string()], std::collections::HashSet::new());
    while let Some(bid) = stack.pop() {
        if !seen.insert(bid.clone()) { continue; }
        let Some(b) = blocks.get(&bid) else { continue };
        if matches!(b.opcode.as_str(),
            "procedures_definition" | "procedures_call" | "procedures_return" | "event_broadcast"
                | "event_broadcast_data" | "event_broadcast_to" | "event_broadcastandwait"
                | "event_broadcast_wait_v2" | "event_broadcast_data_wait" | "event_return"
                | "control_for" | "control_switch" | "control_if_else_if"
        ) { return true; }
        if let Some(n) = &b.next { stack.push(n.clone()); }
        for v in b.inputs.values() {
            if let Some(id) = v.as_array().and_then(|a| a.get(1)).and_then(Value::as_str) { stack.push(id.to_string()); }
        }
    }
    false
}
