//! BIMObras: o que um agente pede, pela porta de controle (`bridge`), sobre os projetos abertos na janela, cada um numa aba, e
//! sobre a sua própria sessão. Cada conexão é uma sessão de agente: tem nome (o `clientInfo` do cliente MCP, dito com
//! `identify`), e trabalha num projeto seu, escolhido com `use_project`, aberto com `open_project` ou criado com
//! `new_project`, mesmo que o usuário esteja com outra aba na frente. Só a janela responde a isto; uma sessão sem janela
//! (`bimcraft-cli mcp` sem `--connect`) diz por quê ([`SO_NA_JANELA`]).
//!
//! - `{"op": "identify", "name": "claude-code"}`: o nome com que a sessão aparece no painel Agentes;
//! - `{"op": "projects"}`: os projetos abertos (número, nome, arquivo, obra ligada, quem está usando, qual está na frente);
//! - `{"op": "use_project", "project": 2}`: a sessão passa a trabalhar no projeto 2;
//! - `{"op": "open_project", "path": "..."}` e `{"op": "new_project", "name": "..."}`: abrem numa aba nova, atrás da do
//!   usuário, e a sessão passa a trabalhar nela;
//! - `{"op": "show_project"}`: traz para a frente o projeto da sessão (só quando o agente pede).

use serde_json::{Map, Value};

/// O que só uma janela responde: os projetos dela e as sessões dos agentes.
pub const SO_NA_JANELA: &str = "the open projects and the agent sessions are a window's: start bimcraft --control 0 (or File > Settings \
                                > Agents) and use bimcraft-cli mcp --connect";

/// Um pedido sobre os projetos da janela ou sobre a sessão do agente.
#[derive(Clone, Debug, PartialEq)]
pub enum Pedido {
    /// O nome do cliente, para o painel Agentes.
    Identify {
        name: String,
    },
    Projects,
    UseProject {
        project: u32,
    },
    OpenProject {
        path: String,
    },
    NewProject {
        name: Option<String>,
    },
    ShowProject,
}

impl Pedido {
    /// Lê o pedido `op` com os campos `o`; nenhum quando `op` não é um destes.
    pub fn ler(op: &str, o: &Map<String, Value>) -> Option<Result<Pedido, String>> {
        let texto = |chave: &str, op: &str| {
            o.get(chave).and_then(Value::as_str).map(str::to_string).ok_or_else(|| format!("`{op}` needs `{chave}`, a string"))
        };
        Some(match op {
            "identify" => texto("name", op).map(|name| Pedido::Identify { name }),
            "projects" => Ok(Pedido::Projects),
            "use_project" => match o.get("project").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()) {
                Some(project) => Ok(Pedido::UseProject { project }),
                None => Err("`use_project` needs `project`, the number list_projects gives".into()),
            },
            "open_project" => texto("path", op).map(|path| Pedido::OpenProject { path }),
            "new_project" => match o.get("name") {
                None | Some(Value::Null) => Ok(Pedido::NewProject { name: None }),
                Some(Value::String(s)) => Ok(Pedido::NewProject { name: Some(s.clone()) }),
                Some(_) => Err("`name` is a string".into()),
            },
            "show_project" => Ok(Pedido::ShowProject),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::{Access, Error, Request, parse, run};
    use crate::engine::Session;
    use serde_json::json;

    const T: &str = "t";

    fn ler(v: Value) -> Result<Request, Error> {
        let mut v = v;
        v["token"] = json!(T);
        parse(&v.to_string(), T)
    }

    #[test]
    fn os_pedidos_dos_projetos_sao_lidos_e_uma_sessao_sem_janela_diz_por_que_nao_responde() {
        assert_eq!(ler(json!({"op": "projects"})), Ok(Request::Projetos(Pedido::Projects)));
        assert_eq!(
            ler(json!({"op": "identify", "name": "claude-code"})),
            Ok(Request::Projetos(Pedido::Identify { name: "claude-code".into() }))
        );
        assert_eq!(ler(json!({"op": "use_project", "project": 2})), Ok(Request::Projetos(Pedido::UseProject { project: 2 })));
        assert_eq!(
            ler(json!({"op": "open_project", "path": "/a.bimc"})),
            Ok(Request::Projetos(Pedido::OpenProject { path: "/a.bimc".into() }))
        );
        assert_eq!(ler(json!({"op": "new_project"})), Ok(Request::Projetos(Pedido::NewProject { name: None })));
        assert_eq!(ler(json!({"op": "show_project"})), Ok(Request::Projetos(Pedido::ShowProject)));
        for errado in [
            json!({"op": "use_project"}),
            json!({"op": "use_project", "project": "dois"}),
            json!({"op": "open_project"}),
            json!({"op": "new_project", "name": 3}),
        ] {
            assert!(matches!(ler(errado.clone()), Err(Error::Request(_))), "{errado}");
        }
        let mut s = Session::new();
        assert_eq!(run(&mut s, &Request::Projetos(Pedido::Projects), Access::Edit), Err(SO_NA_JANELA.into()));
    }
}
