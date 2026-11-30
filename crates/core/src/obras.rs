//! BIMObras: o modelo ligado a uma obra do Obras (obras.eng.br) e os quantitativos que vão para ela.
//!
//! O vínculo fica nos parâmetros do projeto (`ProjectInfo::params`, os de categoria `project`), sem mudar o formato do arquivo:
//! o id, o número e o nome da obra, e os documentos que o último envio criou lá (o próximo envio sai como revisão deles).
//!
//! Os quantitativos são só o que o modelo mede, tirado dos relatórios que o núcleo já tem: `quantities` (concreto e forma por
//! categoria e nível), `steel_list` (o aço por bitola) e as tabelas de paredes, pisos, forros, coberturas, portas e janelas
//! (`schedule::table`). Cada linha diz o serviço em português, a unidade, a quantidade, a etapa do orçamento (`area`), de onde
//! saiu no modelo (`onde`) e de que tabela (`observacao`): é o que a ferramenta `quantitativos_enviar` do Obras recebe.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::model::{Model, Schedule};
use crate::schedule::Field;

/// Os parâmetros do projeto que guardam o vínculo com a obra.
pub const OBRA_ID: &str = "Obra id";
pub const OBRA_NUMERO: &str = "Obra número";
pub const OBRA_NOME: &str = "Obra nome";
/// O documento do modelo (IFC) e o das pranchas (PDF) que o último envio criou na obra.
pub const DOC_IFC: &str = "Obra documento IFC";
pub const DOC_PDF: &str = "Obra documento PDF";

/// Os parâmetros do vínculo e o tipo de cada um, como o comando `parameter` os cria (categoria `project`).
pub const PARAMETROS: [(&str, &str); 5] =
    [(OBRA_ID, "integer"), (OBRA_NUMERO, "text"), (OBRA_NOME, "text"), (DOC_IFC, "integer"), (DOC_PDF, "integer")];

/// A obra a que o modelo está ligado.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vinculo {
    pub id: i64,
    pub numero: String,
    pub nome: String,
    pub doc_ifc: Option<i64>,
    pub doc_pdf: Option<i64>,
}

impl Vinculo {
    /// "Obra 0064 · Pavimentação da Rua X", como o título da janela mostra.
    pub fn rotulo(&self) -> String {
        match (self.numero.trim(), self.nome.trim()) {
            ("", "") => format!("Obra {}", self.id),
            (n, "") => format!("Obra {n}"),
            ("", d) => format!("Obra {} · {d}", self.id),
            (n, d) => format!("Obra {n} · {d}"),
        }
    }
}

/// A obra a que o modelo está ligado, pelos parâmetros do projeto; nenhuma sem o id.
pub fn vinculo(m: &Model) -> Option<Vinculo> {
    let (_, info) = m.project_info()?;
    let numero = |k: &str| info.params.get(k).and_then(Value::as_i64);
    let texto = |k: &str| info.params.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    Some(Vinculo {
        id: numero(OBRA_ID)?,
        numero: texto(OBRA_NUMERO),
        nome: texto(OBRA_NOME),
        doc_ifc: numero(DOC_IFC),
        doc_pdf: numero(DOC_PDF),
    })
}

/// Os parâmetros que ainda faltam no projeto para guardar o vínculo: o nome e o tipo de cada um.
pub fn parametros_que_faltam(m: &Model) -> Vec<(&'static str, &'static str)> {
    PARAMETROS.into_iter().filter(|(nome, _)| !m.parameters.contains_key(*nome)).collect()
}

/// Uma linha do levantamento, como o Obras a recebe (`quantitativos_enviar`).
#[derive(Clone, Debug, PartialEq)]
pub struct Linha {
    pub servico: String,
    pub unidade: String,
    pub quantidade: f64,
    /// A etapa do orçamento: Estrutura, Alvenaria e vedação, Pisos, Forros, Cobertura, Esquadrias.
    pub area: String,
    /// O modelo, o nível e o tipo.
    pub onde: String,
    /// De que tabela do modelo saiu.
    pub observacao: String,
}

impl Linha {
    pub fn json(&self) -> Value {
        json!({
            "servico": self.servico,
            "unidade": self.unidade,
            "quantidade": self.quantidade,
            "area": self.area,
            "onde": self.onde,
            "observacao": self.observacao,
        })
    }
}

/// As linhas do levantamento do modelo `modelo` (o nome que vai em `onde`): `quantidades` é o que o comando `quantities` devolve
/// e `aco`, o que `steel_list` devolve; as paredes, os pisos, os forros, as coberturas, as portas e as janelas vêm das tabelas do
/// próprio modelo. Só o que o modelo mede: uma quantidade zero não vira linha.
pub fn linhas(m: &Model, modelo: &str, quantidades: &Value, aco: &Value) -> Vec<Linha> {
    let mut out = Vec::new();
    estrutura(&mut out, modelo, quantidades);
    armadura(&mut out, modelo, aco);
    for (categoria, servico, area, origem) in [
        ("wall", "Alvenaria e paredes", "Alvenaria e vedação", "tabela de paredes, área líquida (descontados os vãos)"),
        ("floor", "Pisos e contrapisos", "Pisos", "tabela de pisos (sem as lajes estruturais, que estão na Estrutura)"),
        ("ceiling", "Forro", "Forros", "tabela de forros"),
        ("roof", "Cobertura", "Cobertura", "tabela de coberturas, área inclinada"),
    ] {
        areas(&mut out, m, modelo, categoria, servico, area, origem);
    }
    for (categoria, servico, origem) in [("door", "Porta", "tabela de portas"), ("window", "Janela", "tabela de janelas")] {
        esquadrias(&mut out, m, modelo, categoria, servico, origem);
    }
    out
}

/// Duas casas, como o Obras mostra.
fn arredondar(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// Metros com vírgula, de milímetros: `0,80`.
fn metros(mm: f64) -> String {
    format!("{:.2}", mm / 1000.0).replace('.', ",")
}

fn onde(modelo: &str, partes: &[&str]) -> String {
    std::iter::once(modelo).chain(partes.iter().copied().filter(|p| !p.trim().is_empty())).collect::<Vec<_>>().join(" · ")
}

/// O nome de uma categoria estrutural de `quantities`, em português.
fn elemento(categoria: &str) -> &str {
    match categoria {
        "beam" => "vigas",
        "column" | "structuralcolumn" => "pilares",
        "footing" => "sapatas e blocos",
        "stripfooting" => "sapatas corridas e baldrames",
        "floor" => "lajes e pisos de concreto",
        outra => outra,
    }
}

/// Concreto (m³) e forma (m²) por categoria estrutural e nível, de `quantities`.
fn estrutura(out: &mut Vec<Linha>, modelo: &str, quantidades: &Value) {
    let Some(linhas) = quantidades["rows"].as_array() else { return };
    // Por categoria e nível (o parâmetro `by`, se houver, já veio somado por valor).
    let mut soma: BTreeMap<(String, String), (f64, f64)> = BTreeMap::new();
    for l in linhas {
        let chave = (l["category"].as_str().unwrap_or_default().to_string(), l["level"].as_str().unwrap_or_default().to_string());
        let s = soma.entry(chave).or_default();
        s.0 += l["volume_m3"].as_f64().unwrap_or(0.0);
        s.1 += l["formwork_m2"].as_f64().unwrap_or(0.0);
    }
    let origem = "quantitativos de concreto e forma do modelo (comando quantities, regras do BIMCraft)";
    for ((categoria, nivel), (volume, forma)) in soma {
        let nome = elemento(&categoria);
        if arredondar(volume) > 0.0 {
            out.push(Linha {
                servico: format!("Concreto estrutural — {nome}"),
                unidade: "m³".into(),
                quantidade: arredondar(volume),
                area: "Estrutura".into(),
                onde: onde(modelo, &[&nivel, nome]),
                observacao: origem.into(),
            });
        }
        if arredondar(forma) > 0.0 {
            out.push(Linha {
                servico: format!("Forma — {nome}"),
                unidade: "m²".into(),
                quantidade: arredondar(forma),
                area: "Estrutura".into(),
                onde: onde(modelo, &[&nivel, nome]),
                observacao: origem.into(),
            });
        }
    }
}

/// O aço por categoria e bitola, do resumo de `steel_list`.
fn armadura(out: &mut Vec<Linha>, modelo: &str, aco: &Value) {
    let Some(resumo) = aco["summary"].as_array() else { return };
    for r in resumo {
        let peso = arredondar(r["weight_kg"].as_f64().unwrap_or(0.0));
        if peso <= 0.0 {
            continue;
        }
        let categoria = r["grade"].as_str().unwrap_or("aço");
        let bitola = format!("{:.1}", r["diameter"].as_f64().unwrap_or(0.0)).replace('.', ",");
        out.push(Linha {
            servico: format!("Armadura {categoria} ø {bitola} mm"),
            unidade: "kg".into(),
            quantidade: peso,
            area: "Estrutura".into(),
            onde: onde(modelo, &[&format!("{} barras", r["count"].as_u64().unwrap_or(0))]),
            observacao: "lista de aço do modelo (comando steel_list), por categoria e bitola".into(),
        });
    }
}

fn campo(nome: &str) -> Field {
    Field { name: nome.into(), ..Field::default() }
}

/// As linhas de uma tabela do modelo, cada uma com os valores dos campos pedidos; nenhuma se a tabela não sair.
fn tabela(m: &Model, categoria: &str, campos: &[&str]) -> Vec<Vec<Value>> {
    let sc = Schedule { of: categoria.into(), fields: campos.iter().map(|c| campo(c)).collect(), ..Schedule::default() };
    crate::schedule::table(m, &sc).map(|t| t.rows).unwrap_or_default()
}

fn texto(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or_default().to_string()
}

/// m² por tipo e nível de uma categoria de área (paredes, pisos, forros, coberturas); os pisos estruturais ficam de fora.
fn areas(out: &mut Vec<Linha>, m: &Model, modelo: &str, categoria: &str, servico: &str, area: &str, origem: &str) {
    let estrutural = categoria == "floor";
    let campos: &[&str] = if estrutural { &["Type", "Level", "Area", "Structural"] } else { &["Type", "Level", "Area"] };
    let mut soma: BTreeMap<(String, String), f64> = BTreeMap::new();
    for linha in tabela(m, categoria, campos) {
        if estrutural && linha.get(3).and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let chave = (texto(linha.first()), texto(linha.get(1)));
        *soma.entry(chave).or_default() += linha.get(2).and_then(Value::as_f64).unwrap_or(0.0);
    }
    for ((tipo, nivel), m2) in soma {
        if arredondar(m2) <= 0.0 {
            continue;
        }
        let nome = if tipo.is_empty() { servico.to_string() } else { format!("{servico} — {tipo}") };
        out.push(Linha {
            servico: nome,
            unidade: "m²".into(),
            quantidade: arredondar(m2),
            area: area.into(),
            onde: onde(modelo, &[&nivel, &tipo]),
            observacao: format!("{origem} do modelo"),
        });
    }
}

/// Portas e janelas: unidades por tipo e dimensão (largura × altura), com os níveis em que estão.
fn esquadrias(out: &mut Vec<Linha>, m: &Model, modelo: &str, categoria: &str, servico: &str, origem: &str) {
    let mut grupos: BTreeMap<(String, String, String), (u64, BTreeSet<String>)> = BTreeMap::new();
    for linha in tabela(m, categoria, &["Type", "Width", "Height", "Level"]) {
        let largura = metros(linha.get(1).and_then(Value::as_f64).unwrap_or(0.0));
        let altura = metros(linha.get(2).and_then(Value::as_f64).unwrap_or(0.0));
        let g = grupos.entry((texto(linha.first()), largura, altura)).or_default();
        g.0 += 1;
        g.1.insert(texto(linha.get(3)));
    }
    for ((tipo, largura, altura), (quantas, niveis)) in grupos {
        let niveis: Vec<&str> = niveis.iter().map(String::as_str).filter(|n| !n.is_empty()).collect();
        let tipo_e = if tipo.is_empty() { String::new() } else { format!(" {tipo}") };
        out.push(Linha {
            servico: format!("{servico}{tipo_e} {largura} × {altura} m"),
            unidade: "un".into(),
            quantidade: quantas as f64,
            area: "Esquadrias".into(),
            onde: onde(modelo, &[&niveis.join(", "), &tipo]),
            observacao: format!("{origem} do modelo (largura × altura)"),
        });
    }
}

/// O nome que o levantamento leva no Obras: `BIMObras — <modelo>`.
pub fn nome_do_arquivo(modelo: &str) -> String {
    format!("{} — {modelo}", crate::brand::NAME)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::engine::Session;
    use crate::sample::SAMPLE;

    fn exemplo() -> (Session, Vec<Linha>) {
        let mut s = Session::new();
        s.script(SAMPLE).unwrap();
        let q = s.execute("quantities", &json!({})).unwrap();
        let a = s.execute("steel_list", &json!({})).unwrap();
        let l = linhas(&s.model, "Sample House", &q, &a);
        (s, l)
    }

    #[test]
    fn o_exemplo_vira_linhas_do_que_o_modelo_mede() {
        let (s, l) = exemplo();
        for linha in &l {
            assert!(linha.quantidade > 0.0, "{linha:?}");
            assert!(linha.onde.starts_with("Sample House"), "{linha:?}");
            assert!(!linha.observacao.is_empty() && !linha.area.is_empty(), "{linha:?}");
        }
        let da = |area: &str| l.iter().filter(|x| x.area == area).collect::<Vec<_>>();
        let paredes = da("Alvenaria e vedação");
        assert!(!paredes.is_empty() && paredes.iter().all(|p| p.unidade == "m²" && p.servico.starts_with("Alvenaria")), "{l:#?}");
        // A área das paredes é a líquida, a mesma da tabela de paredes do modelo.
        let tabela: f64 = super::tabela(&s.model, "wall", &["Area"]).iter().filter_map(|r| r[0].as_f64()).sum();
        let somadas: f64 = paredes.iter().map(|p| p.quantidade).sum();
        assert!((tabela - somadas).abs() < 0.05 * paredes.len() as f64, "{tabela} × {somadas}");
        let esquadrias = da("Esquadrias");
        assert!(esquadrias.iter().any(|e| e.servico.starts_with("Porta")) && esquadrias.iter().any(|e| e.servico.starts_with("Janela")));
        assert!(esquadrias.iter().all(|e| e.unidade == "un" && e.quantidade.fract() == 0.0 && e.servico.contains(" × ")));
        let portas: f64 = esquadrias.iter().filter(|e| e.servico.starts_with("Porta")).map(|e| e.quantidade).sum();
        assert_eq!(portas as usize, super::tabela(&s.model, "door", &["Type"]).len());
        assert!(da("Estrutura").iter().any(|e| e.unidade == "m³" && e.servico.starts_with("Concreto")), "{l:#?}");
        let json = l[0].json();
        for k in ["servico", "unidade", "quantidade", "area", "onde", "observacao"] {
            assert!(json.get(k).is_some(), "{k}");
        }
    }

    #[test]
    fn sem_nada_medido_nao_ha_linha() {
        let s = Session::new();
        assert!(linhas(&s.model, "Vazio", &json!({}), &json!({})).is_empty());
        assert!(
            linhas(&s.model, "Vazio", &json!({"rows": [{"category": "beam", "level": "L1", "volume_m3": 0.0}]}), &json!({})).is_empty()
        );
    }

    #[test]
    fn uma_viga_armada_da_o_aco_por_bitola_na_estrutura() {
        // Uma viga 200 × 500 de 6 m: 3 ø16 embaixo e 2 ø12,5 em cima (CA-50), estribos ø5 a cada 15 cm (CA-60).
        let mut s = Session::new();
        let viga = s.execute("beam", &json!({"points": [[0, 0], [6000, 0]]})).unwrap()["ids"][0].clone();
        let armar = json!({
            "host": viga, "cover": 25, "grade": "CA-50", "grade_stirrup": "CA-60",
            "bottom": {"count": 3, "diameter": 16}, "top": {"count": 2, "diameter": 12.5},
            "stirrup": {"diameter": 5, "spacing": 150},
        });
        s.execute("reinforce", &armar).unwrap();
        let q = s.execute("quantities", &json!({})).unwrap();
        let a = s.execute("steel_list", &json!({})).unwrap();
        let l = linhas(&s.model, "Viga", &q, &a);
        let aco: Vec<&Linha> = l.iter().filter(|x| x.servico.starts_with("Armadura")).collect();
        let servicos: Vec<&str> = aco.iter().map(|x| x.servico.as_str()).collect();
        assert_eq!(servicos.len(), 3, "{servicos:?}");
        for esperado in ["Armadura CA-50 ø 16,0 mm", "Armadura CA-50 ø 12,5 mm", "Armadura CA-60 ø 5,0 mm"] {
            assert!(servicos.contains(&esperado), "{esperado} em {servicos:?}");
        }
        for x in &aco {
            assert_eq!((x.unidade.as_str(), x.area.as_str()), ("kg", "Estrutura"), "{x:?}");
            assert!(x.quantidade > 0.0, "{x:?}");
        }
        // Cada bitola pesa o que a lista de aço do modelo diz, e o todo fecha com ela.
        let total: f64 = aco.iter().map(|x| x.quantidade).sum();
        let lista = a["totals"]["weight_kg"].as_f64().unwrap();
        assert!((total - lista).abs() < 0.01 * aco.len() as f64, "{total} × {lista}");
        // 3 barras de 16 mm de 5,95 m pesam 3 × 5,95 × 1,578 ≈ 28,2 kg (a massa nominal da NBR 7480).
        let ø16 = aco.iter().find(|x| x.servico.contains("16,0")).unwrap();
        assert!((ø16.quantidade - 28.2).abs() < 0.5, "{ø16:?}");
        assert!(ø16.onde.contains("3 barras"), "{ø16:?}");
        // E o concreto e a forma da viga, na Estrutura.
        assert!(
            l.iter().any(|x| x.servico == "Concreto estrutural — vigas" && x.unidade == "m³" && (x.quantidade - 0.6).abs() < 0.01),
            "{l:#?}"
        );
        assert!(l.iter().any(|x| x.servico == "Forma — vigas" && x.unidade == "m²"), "{l:#?}");
    }

    #[test]
    fn a_armadura_sai_por_categoria_e_bitola() {
        let s = Session::new();
        let aco = json!({"summary": [{"grade": "CA-50", "diameter": 10.0, "count": 12, "weight_kg": 37.04}]});
        let l = linhas(&s.model, "M", &json!({}), &aco);
        assert_eq!(l.len(), 1);
        assert_eq!((l[0].servico.as_str(), l[0].unidade.as_str(), l[0].quantidade), ("Armadura CA-50 ø 10,0 mm", "kg", 37.04));
    }

    #[test]
    fn o_vinculo_fica_nos_parametros_do_projeto_e_volta() {
        let mut s = Session::new();
        s.script(SAMPLE).unwrap();
        assert!(vinculo(&s.model).is_none());
        assert_eq!(parametros_que_faltam(&s.model).len(), PARAMETROS.len());
        for (nome, tipo) in parametros_que_faltam(&s.model) {
            s.execute("parameter", &json!({"name": nome, "kind": tipo, "categories": ["project"]})).unwrap();
        }
        assert!(parametros_que_faltam(&s.model).is_empty());
        let params = json!({OBRA_ID: 290, OBRA_NUMERO: "0064", OBRA_NOME: "ZZ TESTE", DOC_IFC: 11});
        s.execute("project_info", &json!({"params": params})).unwrap();
        let v = vinculo(&s.model).unwrap();
        assert_eq!((v.id, v.numero.as_str(), v.nome.as_str(), v.doc_ifc, v.doc_pdf), (290, "0064", "ZZ TESTE", Some(11), None));
        assert_eq!(v.rotulo(), "Obra 0064 · ZZ TESTE");
        // Salvo e aberto de novo, o vínculo continua (o formato do arquivo não muda).
        let (lido, _) = crate::model::Model::read(&s.model.to_json().unwrap()).unwrap();
        assert_eq!(vinculo(&lido), Some(v));
    }
}
