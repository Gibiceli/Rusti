use rusti_core::{
    BinaryOp, BlockKind, BlockNode, ColorRgba, Expr, HatBlock, ObjectDef, ObjectKind, Project,
    PropKind, UnaryOp, Value,
};
use std::collections::{BTreeMap, HashSet};

const MAX_CALL_DEPTH: usize = 32;
const MAX_REPEAT_ITERATIONS: usize = 10_000;
const MAX_LOGS: usize = 200;

#[derive(Debug, Default, Clone)]
pub struct InputState {
    pub keys_down: HashSet<String>,
    pub keys_just_pressed: HashSet<String>,
    pub mouse_x: f32,
    pub mouse_y: f32,
    pub mouse_down: bool,
    pub mouse_just_pressed: bool,
}

#[derive(Debug, Clone)]
pub struct RuntimeWorld {
    pub active_scene_id: String,
    pub viewport_width: f32,
    pub viewport_height: f32,
    pub background: ColorRgba,
    pub objects: BTreeMap<String, ObjectDef>,
    pub scene_order: Vec<String>,
    pub globals: BTreeMap<String, Value>,
    pub timer: f64,
    pub dt: f64,
    pub logs: Vec<String>,
    rng_state: u64,
    pending_messages: Vec<String>,
    pending_scene_load: Option<String>,
}

enum FlowControl {
    Continue,
    StopScript,
}

impl RuntimeWorld {
    pub fn from_project(project: &Project) -> Self {
        let mut world = Self {
            active_scene_id: project.manifest.start_scene.clone(),
            viewport_width: project.manifest.viewport_width as f32,
            viewport_height: project.manifest.viewport_height as f32,
            background: ColorRgba::rgb(22, 24, 29),
            objects: BTreeMap::new(),
            scene_order: Vec::new(),
            globals: project.manifest.globals.clone(),
            timer: 0.0,
            dt: 1.0 / 60.0,
            logs: Vec::new(),
            rng_state: 0x9E37_79B9_7F4A_7C15,
            pending_messages: Vec::new(),
            pending_scene_load: None,
        };
        world.load_scene_internal(project, &project.manifest.start_scene);
        world
    }

    fn load_scene_internal(&mut self, project: &Project, scene_id: &str) {
        self.objects.clear();
        self.scene_order.clear();
        self.active_scene_id = scene_id.to_string();

        if let Some(scene) = project.scenes.get(scene_id) {
            self.background = scene.background;
            for obj_id in &scene.objects {
                if let Some(obj) = project.objects.get(obj_id) {
                    self.objects.insert(obj_id.clone(), obj.clone());
                    self.scene_order.push(obj_id.clone());
                }
            }
            self.sort_render_order();
        }
    }

    fn sort_render_order(&mut self) {
        let objs = &self.objects;
        self.scene_order.sort_by_key(|id| objs.get(id).map(|o| o.z_index).unwrap_or(0));
    }

    pub fn start(&mut self, project: &Project) {
        let input = InputState::default();
        let ids = self.scene_order.clone();
        for obj_id in ids {
            self.run_matching_hats(project, &obj_id, &input, |hat| matches!(hat, HatBlock::OnStart));
        }
        self.drain_messages(project, &input);
    }

    pub fn step(&mut self, project: &Project, input: &InputState, dt: f32) {
        let dt_clamped = (dt as f64).clamp(0.0001, 0.1);
        self.dt = dt_clamped;
        self.timer += dt_clamped;

        let ids = self.scene_order.clone();

        // 1. Key pressed events
        if !input.keys_just_pressed.is_empty() {
            for obj_id in &ids {
                self.run_matching_hats(project, obj_id, input, |hat| match hat {
                    HatBlock::OnKeyPressed { key } => {
                        input.keys_just_pressed.contains(&key.to_lowercase())
                            || input.keys_just_pressed.contains(key)
                    }
                    _ => false,
                });
            }
        }

        // 2. Click events (check top-most visible object first)
        if input.mouse_just_pressed {
            for obj_id in ids.iter().rev() {
                if self.point_hits_object(obj_id, input.mouse_x, input.mouse_y) {
                    self.run_matching_hats(project, obj_id, input, |hat| {
                        matches!(hat, HatBlock::OnClicked)
                    });
                    break;
                }
            }
        }

        // 3. Per-frame update
        for obj_id in &ids {
            self.run_matching_hats(project, obj_id, input, |hat| matches!(hat, HatBlock::OnUpdate));
        }

        // 4. Broadcast messages
        self.drain_messages(project, input);

        // 5. Scene transition if requested
        if let Some(next_scene) = self.pending_scene_load.take() {
            self.load_scene_internal(project, &next_scene);
            self.start(project);
        }
    }

    fn drain_messages(&mut self, project: &Project, input: &InputState) {
        let mut rounds = 0;
        while !self.pending_messages.is_empty() && rounds < 8 {
            rounds += 1;
            let msgs = std::mem::take(&mut self.pending_messages);
            let ids = self.scene_order.clone();
            for msg in msgs {
                for obj_id in &ids {
                    self.run_matching_hats(project, obj_id, input, |hat| match hat {
                        HatBlock::OnMessage { name } => name == &msg,
                        _ => false,
                    });
                }
            }
        }
    }

    fn run_matching_hats<F>(
        &mut self,
        project: &Project,
        object_id: &str,
        input: &InputState,
        predicate: F,
    ) where
        F: Fn(&HatBlock) -> bool,
    {
        let Some(script) = project.scripts.get(object_id) else {
            return;
        };
        let empty_locals = BTreeMap::new();
        for stack in &script.stacks {
            if predicate(&stack.hat) {
                let _ = self.exec_blocks(
                    project,
                    object_id,
                    &stack.blocks,
                    input,
                    &empty_locals,
                    0,
                );
            }
        }
    }

    fn exec_blocks(
        &mut self,
        project: &Project,
        object_id: &str,
        blocks: &[BlockNode],
        input: &InputState,
        locals: &BTreeMap<String, Value>,
        depth: usize,
    ) -> FlowControl {
        if depth > MAX_CALL_DEPTH {
            self.push_log("Límite de profundidad de llamadas alcanzado.");
            return FlowControl::StopScript;
        }

        for node in blocks {
            match &node.kind {
                BlockKind::MoveBy { dx, dy } => {
                    let dx_val = self.eval_expr(object_id, dx, input, locals).as_number() as f32;
                    let dy_val = self.eval_expr(object_id, dy, input, locals).as_number() as f32;
                    if let Some(obj) = self.objects.get_mut(object_id) {
                        obj.transform.x += dx_val;
                        obj.transform.y += dy_val;
                    }
                }
                BlockKind::SetPosition { x, y } => {
                    let x_val = self.eval_expr(object_id, x, input, locals).as_number() as f32;
                    let y_val = self.eval_expr(object_id, y, input, locals).as_number() as f32;
                    if let Some(obj) = self.objects.get_mut(object_id) {
                        obj.transform.x = x_val;
                        obj.transform.y = y_val;
                    }
                }
                BlockKind::RotateBy { degrees } => {
                    let deg = self.eval_expr(object_id, degrees, input, locals).as_number() as f32;
                    if let Some(obj) = self.objects.get_mut(object_id) {
                        obj.transform.rotation = (obj.transform.rotation + deg) % 360.0;
                    }
                }
                BlockKind::SetRotation { degrees } => {
                    let deg = self.eval_expr(object_id, degrees, input, locals).as_number() as f32;
                    if let Some(obj) = self.objects.get_mut(object_id) {
                        obj.transform.rotation = deg % 360.0;
                    }
                }
                BlockKind::MoveForward { steps } => {
                    let s = self.eval_expr(object_id, steps, input, locals).as_number() as f32;
                    if let Some(obj) = self.objects.get_mut(object_id) {
                        let rad = obj.transform.rotation.to_radians();
                        obj.transform.x += rad.cos() * s;
                        obj.transform.y += rad.sin() * s;
                    }
                }
                BlockKind::BounceOnEdge => {
                    let half_w = self.viewport_width * 0.5;
                    let half_h = self.viewport_height * 0.5;
                    if let Some(obj) = self.objects.get_mut(object_id) {
                        let (bw, bh) = obj.visual.bounds();
                        let hw = bw * obj.transform.scale_x.abs() * 0.5;
                        let hh = bh * obj.transform.scale_y.abs() * 0.5;
                        if obj.transform.x - hw < -half_w {
                            obj.transform.x = -half_w + hw;
                            obj.transform.rotation = 180.0 - obj.transform.rotation;
                        } else if obj.transform.x + hw > half_w {
                            obj.transform.x = half_w - hw;
                            obj.transform.rotation = 180.0 - obj.transform.rotation;
                        }
                        if obj.transform.y - hh < -half_h {
                            obj.transform.y = -half_h + hh;
                            obj.transform.rotation = -obj.transform.rotation;
                        } else if obj.transform.y + hh > half_h {
                            obj.transform.y = half_h - hh;
                            obj.transform.rotation = -obj.transform.rotation;
                        }
                    }
                }
                BlockKind::SetVisible { visible } => {
                    let vis = self.eval_expr(object_id, visible, input, locals).as_bool();
                    if let Some(obj) = self.objects.get_mut(object_id) {
                        obj.visible = vis;
                    }
                }
                BlockKind::SetColor { r, g, b, a } => {
                    if let Some(obj) = self.objects.get_mut(object_id) {
                        obj.color = ColorRgba::new(*r, *g, *b, *a);
                    }
                }
                BlockKind::SetText { text } => {
                    let content = self.eval_expr(object_id, text, input, locals).as_text();
                    if let Some(obj) = self.objects.get_mut(object_id) {
                        match &mut obj.visual {
                            ObjectKind::Text { content: c, .. } => *c = content,
                            ObjectKind::Button { label, .. } => *label = content,
                            _ => {}
                        }
                    }
                }
                BlockKind::SetScale { sx, sy } => {
                    let sx_val = self.eval_expr(object_id, sx, input, locals).as_number() as f32;
                    let sy_val = self.eval_expr(object_id, sy, input, locals).as_number() as f32;
                    if let Some(obj) = self.objects.get_mut(object_id) {
                        obj.transform.scale_x = sx_val;
                        obj.transform.scale_y = sy_val;
                    }
                }
                BlockKind::Log { message } => {
                    let msg = self.eval_expr(object_id, message, input, locals).as_text();
                    self.push_log(format!("[{}] {}", object_id, msg));
                }
                BlockKind::If {
                    condition,
                    then_blocks,
                    else_blocks,
                } => {
                    let cond = self.eval_expr(object_id, condition, input, locals).as_bool();
                    let branch = if cond { then_blocks } else { else_blocks };
                    if matches!(
                        self.exec_blocks(project, object_id, branch, input, locals, depth + 1),
                        FlowControl::StopScript
                    ) {
                        return FlowControl::StopScript;
                    }
                }
                BlockKind::Repeat { times, body } => {
                    let count = self
                        .eval_expr(object_id, times, input, locals)
                        .as_number()
                        .max(0.0)
                        .min(MAX_REPEAT_ITERATIONS as f64) as usize;
                    for _ in 0..count {
                        if matches!(
                            self.exec_blocks(project, object_id, body, input, locals, depth + 1),
                            FlowControl::StopScript
                        ) {
                            return FlowControl::StopScript;
                        }
                    }
                }
                BlockKind::Broadcast { message } => {
                    self.pending_messages.push(message.clone());
                }
                BlockKind::LoadScene { scene } => {
                    self.pending_scene_load = Some(scene.clone());
                }
                BlockKind::CallCustom { name, args } => {
                    let evaluated: Vec<Value> = args
                        .iter()
                        .map(|a| self.eval_expr(object_id, a, input, locals))
                        .collect();
                    if let Some(script) = project.scripts.get(object_id) {
                        if let Some(stack) = script.stacks.iter().find(|s| match &s.hat {
                            HatBlock::OnCustom { name: n, .. } => n == name,
                            _ => false,
                        }) {
                            let mut call_locals = BTreeMap::new();
                            if let HatBlock::OnCustom { params, .. } = &stack.hat {
                                for (idx, p) in params.iter().enumerate() {
                                    if let Some(val) = evaluated.get(idx) {
                                        call_locals.insert(p.clone(), val.clone());
                                    }
                                }
                            }
                            let _ = self.exec_blocks(
                                project,
                                object_id,
                                &stack.blocks,
                                input,
                                &call_locals,
                                depth + 1,
                            );
                        }
                    }
                }
                BlockKind::StopScript => return FlowControl::StopScript,
                BlockKind::SetVar {
                    name,
                    value,
                    global,
                } => {
                    let val = self.eval_expr(object_id, value, input, locals);
                    if *global {
                        self.globals.insert(name.clone(), val);
                    } else if let Some(obj) = self.objects.get_mut(object_id) {
                        obj.variables.insert(name.clone(), val);
                    }
                }
                BlockKind::ChangeVar {
                    name,
                    delta,
                    global,
                } => {
                    let d = self.eval_expr(object_id, delta, input, locals).as_number();
                    if *global {
                        let cur = self
                            .globals
                            .get(name)
                            .map(Value::as_number)
                            .unwrap_or(0.0);
                        self.globals.insert(name.clone(), Value::Number(cur + d));
                    } else if let Some(obj) = self.objects.get_mut(object_id) {
                        let cur = obj
                            .variables
                            .get(name)
                            .map(Value::as_number)
                            .unwrap_or(0.0);
                        obj.variables.insert(name.clone(), Value::Number(cur + d));
                    }
                }
            }
        }

        FlowControl::Continue
    }

    pub fn eval_expr(
        &mut self,
        object_id: &str,
        expr: &Expr,
        input: &InputState,
        locals: &BTreeMap<String, Value>,
    ) -> Value {
        match expr {
            Expr::Literal { value } => value.clone(),
            Expr::Var { name } => {
                if let Some(v) = locals.get(name) {
                    return v.clone();
                }
                self.objects
                    .get(object_id)
                    .and_then(|o| o.variables.get(name))
                    .cloned()
                    .unwrap_or_default()
            }
            Expr::GlobalVar { name } => self.globals.get(name).cloned().unwrap_or_default(),
            Expr::SelfProp { prop } => {
                let Some(obj) = self.objects.get(object_id) else {
                    return Value::default();
                };
                match prop {
                    PropKind::X => Value::Number(obj.transform.x as f64),
                    PropKind::Y => Value::Number(obj.transform.y as f64),
                    PropKind::Rotation => Value::Number(obj.transform.rotation as f64),
                    PropKind::ScaleX => Value::Number(obj.transform.scale_x as f64),
                    PropKind::ScaleY => Value::Number(obj.transform.scale_y as f64),
                    PropKind::Visible => Value::Bool(obj.visible),
                }
            }
            Expr::KeyDown { key } => Value::Bool(
                input.keys_down.contains(&key.to_lowercase()) || input.keys_down.contains(key),
            ),
            Expr::MouseX => Value::Number(input.mouse_x as f64),
            Expr::MouseY => Value::Number(input.mouse_y as f64),
            Expr::MouseDown => Value::Bool(input.mouse_down),
            Expr::DeltaTime => Value::Number(self.dt),
            Expr::Timer => Value::Number(self.timer),
            Expr::Touching { target } => Value::Bool(self.is_touching(object_id, target)),
            Expr::Binary { op, left, right } => {
                let l = self.eval_expr(object_id, left, input, locals);
                let r = self.eval_expr(object_id, right, input, locals);
                match op {
                    BinaryOp::Add => Value::Number(l.as_number() + r.as_number()),
                    BinaryOp::Sub => Value::Number(l.as_number() - r.as_number()),
                    BinaryOp::Mul => Value::Number(l.as_number() * r.as_number()),
                    BinaryOp::Div => {
                        let denom = r.as_number();
                        Value::Number(if denom.abs() < f64::EPSILON {
                            0.0
                        } else {
                            l.as_number() / denom
                        })
                    }
                    BinaryOp::Mod => {
                        let denom = r.as_number();
                        Value::Number(if denom.abs() < f64::EPSILON {
                            0.0
                        } else {
                            l.as_number() % denom
                        })
                    }
                    BinaryOp::Eq => Value::Bool(l.as_text() == r.as_text()),
                    BinaryOp::Neq => Value::Bool(l.as_text() != r.as_text()),
                    BinaryOp::Lt => Value::Bool(l.as_number() < r.as_number()),
                    BinaryOp::Lte => Value::Bool(l.as_number() <= r.as_number()),
                    BinaryOp::Gt => Value::Bool(l.as_number() > r.as_number()),
                    BinaryOp::Gte => Value::Bool(l.as_number() >= r.as_number()),
                    BinaryOp::And => Value::Bool(l.as_bool() && r.as_bool()),
                    BinaryOp::Or => Value::Bool(l.as_bool() || r.as_bool()),
                    BinaryOp::Concat => Value::Text(format!("{}{}", l.as_text(), r.as_text())),
                }
            }
            Expr::Unary { op, operand } => {
                let v = self.eval_expr(object_id, operand, input, locals);
                match op {
                    UnaryOp::Neg => Value::Number(-v.as_number()),
                    UnaryOp::Not => Value::Bool(!v.as_bool()),
                    UnaryOp::Abs => Value::Number(v.as_number().abs()),
                    UnaryOp::Round => Value::Number(v.as_number().round()),
                }
            }
            Expr::Random { min, max } => {
                let lo = self.eval_expr(object_id, min, input, locals).as_number();
                let hi = self.eval_expr(object_id, max, input, locals).as_number();
                let t = self.next_rand_f64();
                Value::Number(lo + (hi - lo) * t)
            }
        }
    }

    fn next_rand_f64(&mut self) -> f64 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        (x as f64) / (u64::MAX as f64)
    }

    fn object_aabb(&self, obj: &ObjectDef) -> (f32, f32, f32, f32) {
        let (w, h) = if let Some(col) = &obj.collider {
            (col.width, col.height)
        } else {
            obj.visual.bounds()
        };
        let hw = w * obj.transform.scale_x.abs() * 0.5;
        let hh = h * obj.transform.scale_y.abs() * 0.5;
        (
            obj.transform.x - hw,
            obj.transform.y - hh,
            obj.transform.x + hw,
            obj.transform.y + hh,
        )
    }

    fn point_hits_object(&self, object_id: &str, px: f32, py: f32) -> bool {
        let Some(obj) = self.objects.get(object_id) else {
            return false;
        };
        if !obj.visible {
            return false;
        }
        let (x0, y0, x1, y1) = self.object_aabb(obj);
        px >= x0 && px <= x1 && py >= y0 && py <= y1
    }

    fn is_touching(&self, object_id: &str, target: &str) -> bool {
        let Some(a) = self.objects.get(object_id) else {
            return false;
        };
        if !a.visible {
            return false;
        }
        let (ax0, ay0, ax1, ay1) = self.object_aabb(a);
        for (id, b) in &self.objects {
            if id == object_id || !b.visible {
                continue;
            }
            let matches_target =
                id == target || b.name == target || b.tags.iter().any(|t| t == target);
            if !matches_target {
                continue;
            }
            let (bx0, by0, bx1, by1) = self.object_aabb(b);
            if ax0 <= bx1 && ax1 >= bx0 && ay0 <= by1 && ay1 >= by0 {
                return true;
            }
        }
        false
    }

    fn push_log(&mut self, line: impl Into<String>) {
        if self.logs.len() >= MAX_LOGS {
            self.logs.remove(0);
        }
        self.logs.push(line.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusti_core::{BlockStack, ProjectManifest, ProjectMode, Scene, ScriptFile};
    use std::path::PathBuf;

    #[test]
    fn executes_update_movement_and_collision() {
        let mut scenes = BTreeMap::new();
        scenes.insert(
            "main".to_string(),
            Scene {
                id: "main".to_string(),
                name: "Main".to_string(),
                background: ColorRgba::rgb(20, 22, 26),
                objects: vec!["player".to_string(), "coin".to_string()],
            },
        );

        let mut player = ObjectDef::new_rect("player", "Player", 40.0, 40.0);
        player.transform.x = 0.0;
        let mut coin = ObjectDef::new_rect("coin", "Coin", 30.0, 30.0);
        coin.transform.x = 30.0;

        let mut objects = BTreeMap::new();
        objects.insert("player".to_string(), player);
        objects.insert("coin".to_string(), coin);

        let mut stack = BlockStack::new(HatBlock::OnUpdate, 0.0, 0.0);
        stack.blocks.push(BlockNode::new(BlockKind::MoveBy {
            dx: Expr::num(10.0),
            dy: Expr::num(0.0),
        }));
        stack.blocks.push(BlockNode::new(BlockKind::If {
            condition: Expr::Touching {
                target: "coin".to_string(),
            },
            then_blocks: vec![BlockNode::new(BlockKind::ChangeVar {
                name: "score".to_string(),
                delta: Expr::num(1.0),
                global: true,
            })],
            else_blocks: vec![],
        }));

        let mut scripts = BTreeMap::new();
        scripts.insert(
            "player".to_string(),
            ScriptFile {
                object_id: "player".to_string(),
                custom_blocks: vec![],
                stacks: vec![stack],
            },
        );

        let project = Project {
            root: PathBuf::from("."),
            manifest: ProjectManifest {
                name: "Test".to_string(),
                version: "0.1.0".to_string(),
                mode: ProjectMode::Game2d,
                viewport_width: 800,
                viewport_height: 600,
                start_scene: "main".to_string(),
                globals: BTreeMap::new(),
            },
            scenes,
            objects,
            scripts,
        };

        let mut world = RuntimeWorld::from_project(&project);
        world.start(&project);
        world.step(&project, &InputState::default(), 1.0 / 60.0);

        assert_eq!(world.objects["player"].transform.x, 10.0);
        assert_eq!(world.globals["score"].as_number(), 1.0);
    }
}

