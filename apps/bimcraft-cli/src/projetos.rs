//! BIMObras: `mcp --connect` com vários projetos abertos na janela, cada um numa aba. Cada servidor MCP é uma sessão de agente
//! na janela: diz o nome do cliente (`clientInfo`) quando o cliente se apresenta, e trabalha num projeto seu, mesmo com outro
//! na frente do usuário. `list_projects`, `use_project` e `show_project` são as ferramentas novas; `open` e `new_model`, que
//! antes eram recusados com uma janela, abrem numa aba nova, atrás da do usuário, e a sessão passa a trabalhar nela. O
//! protocolo é o de `bimcraft_core::sessoes`; uma janela sem abas (de antes) diz que não sabe, e a recusa é a de sempre.

use bimcraft_core::sessoes::SO_NA_JANELA;
use serde_json::{Value, json};

use crate::window::Window;

/// O que as instruções dizem a um agente ligado a uma janela.
pub const INSTRUCOES: &str = " You are attached to the window the user has open: what you make is in their projects, to see and \
to undo, and the window's Agents panel shows the user what you do. The window may have several projects open, one per \
tab, and this connection is a session of its own on one of them: list_projects says which are open (number, name, file, linked \
obra, who works on each); use_project picks the one you work on; open and new_model open a file or start a project in a new tab, \
behind the user's, and you work on it from then on. Until you pick one, you work on the project that was in front when you first \
touched one. Your requests run on your project even while the user has another in front: the user is not taken to your tab \
unless you call show_project (only when the user wants to see it). Two agents on the same project take turns, one request at a \
time. Use desktop_context to read the user's selection and active view of your project.";

/// As ferramentas novas.
pub fn tools() -> Value {
    json!([
        {"name": "list_projects", "description": "The projects open in the BIMObras window, one per tab: `project` (its number), `name`, `path`, `unsaved`, the linked `obra`, whether it is in `front`, and which `agents` work on it; `yours` is the one this session works on. Requires mcp --connect.",
         "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}, "annotations": {"readOnlyHint": true}},
        {"name": "use_project", "description": "Work on project `project` (its number, from list_projects) from now on, even while the user has another in front. Requires mcp --connect.",
         "inputSchema": {"type": "object", "properties": {"project": {"type": "integer"}}, "required": ["project"]}},
        {"name": "show_project", "description": "Bring the project this session works on to the front of the window, for the user to see. Only when the user asks to see it: otherwise work behind. Requires mcp --connect.",
         "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false}}
    ])
}

/// Diz à janela o nome do cliente, que o `initialize` traz, para o painel Agentes. Uma janela de antes não sabe: nada.
pub fn apresentar(window: &mut Window, params: &Value) {
    let nome = params["clientInfo"]["name"].as_str().unwrap_or("agente");
    let _ = window.ask(json!({"op": "identify", "name": nome}));
}

/// Se a janela respondeu que não tem abas de projeto (uma de antes).
fn sem_abas(e: &str) -> bool {
    e.contains(SO_NA_JANELA) || e.contains("unknown op")
}

/// Uma ferramenta de projetos, com uma janela (`window`) ou sem; nada quando `name` não é uma delas (nem `open` e `new_model`
/// sem janela, que o servidor faz na sessão própria). `recusa` é o que se diz a quem pede `open` ou `new_model` a uma janela
/// sem abas.
pub fn call(name: &str, args: &Value, window: Option<&mut Window>, recusa: &str) -> Option<Result<Value, String>> {
    let pedido = match name {
        "list_projects" => json!({"op": "projects"}),
        "use_project" => match args["project"].as_u64() {
            Some(n) => json!({"op": "use_project", "project": n}),
            None => return Some(Err("`project` is a project's number, from list_projects".into())),
        },
        "show_project" => json!({"op": "show_project"}),
        "open" if window.is_some() => json!({"op": "open_project", "path": args["path"]}),
        "new_model" if window.is_some() => json!({"op": "new_project", "name": args["name"]}),
        _ => return None,
    };
    let Some(w) = window else { return Some(Err(SO_NA_JANELA.into())) };
    Some(w.ask(pedido).map_err(|e| if matches!(name, "open" | "new_model") && sem_abas(&e) { recusa.to_string() } else { e }))
}
