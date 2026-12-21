//! #1915: o app mobile le o `outcome` do frame `tool_finished` do `/ws` num
//! enum proprio (`ToolOutcome`, em `apps/garraia-mobile/lib/runtime/
//! chat_event.dart`). O enum duplica os codigos de
//! `garraia_agents::DesfechoDaChamada::codigo`, e sem este teste um desfecho
//! novo chegaria ao app como `null` sem quebrar nada.
//!
//! A paridade e cobrada nos dois sentidos — todo codigo do runtime tem
//! variante no app, e nenhuma variante do app aponta para um codigo que o
//! runtime nao emite mais — e tambem para o predicado
//! `resultado_observado`, que o app espelha como `resultObserved`.

use std::collections::BTreeSet;

use garraia_agents::DesfechoDaChamada;

const CHAT_EVENT_DART: &str =
    include_str!("../../../apps/garraia-mobile/lib/runtime/chat_event.dart");

/// Os codigos declarados no corpo de `enum ToolOutcome { ... }`, uma
/// variante por linha no formato `nome('codigo'),` (ou `;` na ultima).
fn codigos_do_app() -> BTreeSet<String> {
    let inicio = CHAT_EVENT_DART
        .find("enum ToolOutcome {")
        .expect("chat_event.dart nao declara `enum ToolOutcome {`");
    let corpo = &CHAT_EVENT_DART[inicio..];
    let fim = corpo
        .find(';')
        .expect("`ToolOutcome` sem o `;` que fecha a lista de variantes");
    corpo["enum ToolOutcome {".len()..fim]
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("//"))
        .map(|l| {
            let abre = l
                .find("('")
                .unwrap_or_else(|| panic!("variante fora do formato `nome('codigo')`: {l}"));
            let fecha = l[abre + 2..]
                .find("')")
                .unwrap_or_else(|| panic!("variante sem `')`: {l}"));
            l[abre + 2..abre + 2 + fecha].to_string()
        })
        .collect()
}

#[test]
fn tool_outcome_do_app_espelha_desfecho_da_chamada() {
    let runtime: BTreeSet<String> = DesfechoDaChamada::TODOS
        .iter()
        .map(|d| d.codigo().to_string())
        .collect();
    assert_eq!(codigos_do_app(), runtime);
}

/// O app decide `resultObserved` como `this != cancelled`. Isso so vale
/// enquanto `Cancelada` for o unico desfecho sem resultado observado; se o
/// runtime ganhar outro, este teste aponta o getter do app para atualizar.
#[test]
fn result_observed_do_app_espelha_resultado_observado() {
    let nao_observados: BTreeSet<&str> = DesfechoDaChamada::TODOS
        .iter()
        .filter(|d| !d.resultado_observado())
        .map(|d| d.codigo())
        .collect();
    assert_eq!(nao_observados, BTreeSet::from(["cancelled"]));
    assert!(
        CHAT_EVENT_DART.contains("bool get resultObserved => this != cancelled;"),
        "o getter `resultObserved` do app mudou; revise este teste junto"
    );
}
