/**
 * Garra Setup (#2088, S05) — tela "Verificar meu computador".
 *
 * A tela NAO decide nada: chama `setup_verificar_computador` na casca e exibe
 * o `Diagnostico` do core (recomendacao, nivel e motivos ja calculados). Duas
 * regras que os testes travam:
 *   1. sonda inconclusiva aparece como "Nao foi possivel medir", nunca como
 *      zero nem como "sem GPU" (a ausencia de NVIDIA nao e veredito);
 *   2. falha do comando vira mensagem acionavel com o botao de novo disponivel
 *      — a tela nunca fica em "Sondando…" para sempre.
 *
 * Script externo por causa da CSP `script-src 'self'` do app (#1636 F3).
 */
(function () {
  'use strict';

  const GIB = 1024 * 1024 * 1024;

  const ROTULO_CAPACIDADE = {
    ok: 'OK',
    ausente: 'Não encontrado',
    insuficiente: 'Insuficiente',
    desconhecida: 'Não foi possível medir',
  };

  const ROTULO_NIVEL = {
    recomendado: 'Recomendado',
    possivel: 'Possível, com pouca margem',
    insuficiente: 'Não cabe neste computador',
    desconhecido: 'Não foi possível concluir',
  };

  function $(id) {
    const el = document.getElementById(id);
    if (!el) throw new Error('elemento ausente: #' + id);
    return el;
  }

  function mostrar(el, visivel) {
    el.classList.toggle('hidden', !visivel);
  }

  function texto(el, valor) {
    el.textContent = valor == null ? '' : String(valor);
  }

  function gib(bytes) {
    return (Number(bytes) / GIB).toFixed(1) + ' GiB';
  }

  /** Pinta um card de dimensão (cpu/gpu/disco) com rótulo + detalhe do core. */
  function pintarCampo(nome, campo) {
    const card = $('card-' + nome);
    const estado = (campo && campo.estado) || 'desconhecida';
    card.classList.remove(
      'estado-ok', 'estado-ausente', 'estado-insuficiente', 'estado-desconhecida',
    );
    card.classList.add('estado-' + estado);
    texto($('diag-' + nome + '-valor'), ROTULO_CAPACIDADE[estado] || ROTULO_CAPACIDADE.desconhecida);
    const detalhe = campo && campo.detalhe ? campo.detalhe : '';
    texto($('diag-' + nome + '-detalhe'), detalhe);
    mostrar($('diag-' + nome + '-detalhe'), detalhe !== '');
  }

  function pintarMemoria(diag) {
    const valor = $('diag-memoria-valor');
    const detalhe = $('diag-memoria-detalhe');
    const bytes = diag.memoria_bytes;
    if (typeof bytes === 'number' && bytes > 0) {
      texto(valor, gib(bytes));
      texto(detalhe, 'limite usado para escolher o modelo');
    } else {
      texto(valor, ROTULO_CAPACIDADE.desconhecida);
      texto(detalhe, 'memória não informada pela sonda');
    }
  }

  function pintarRecomendacao(diag) {
    const rec = diag.recomendacao;
    if (!rec || !rec.modelo) {
      texto($('diag-recomendacao-valor'), 'Nenhum modelo do catálogo cabe neste computador.');
      texto($('diag-recomendacao-detalhe'), 'As dimensões acima explicam o motivo.');
      $('diag-motivos').replaceChildren();
      return;
    }
    texto($('diag-recomendacao-valor'), rec.modelo.nome);
    const nivel = ROTULO_NIVEL[rec.nivel] || ROTULO_NIVEL.desconhecido;
    texto(
      $('diag-recomendacao-detalhe'),
      nivel + ' · ~' + gib(rec.modelo.tamanho_bytes) + ' para baixar · ' +
        rec.modelo.contexto_tokens + ' tokens de contexto · ' + rec.modelo.licenca,
    );
    const lista = $('diag-motivos');
    lista.replaceChildren();
    for (const motivo of rec.motivos || []) {
      const li = document.createElement('li');
      li.textContent = motivo;
      lista.appendChild(li);
    }
  }

  function pintar(diag) {
    pintarCampo('cpu', diag.cpu);
    pintarCampo('gpu', diag.gpu);
    pintarCampo('disco', diag.disco);
    pintarMemoria(diag);
    pintarRecomendacao(diag);
    mostrar($('diagnostico'), true);
  }

  function limpar() {
    mostrar($('diagnostico'), false);
    mostrar($('verificar-erro'), false);
    texto($('verificar-erro'), '');
  }

  async function verificar() {
    const botao = $('btn-verificar');
    const status = $('verificar-status');
    limpar();
    botao.disabled = true;
    mostrar(status, true);
    try {
      if (!window.__TAURI__ || !window.__TAURI__.core || !window.__TAURI__.core.invoke) {
        throw new Error('interface sem a ponte do aplicativo');
      }
      const diag = await window.__TAURI__.core.invoke('setup_verificar_computador');
      pintar(diag || {});
      botao.textContent = 'Verificar de novo';
    } catch (erro) {
      texto(
        $('verificar-erro'),
        'Não foi possível verificar este computador: ' + (erro && erro.message ? erro.message : erro) +
          '. Tente de novo; se continuar, abra o Garra da linha de comando.',
      );
      mostrar($('verificar-erro'), true);
    } finally {
      mostrar(status, false);
      botao.disabled = false;
    }
  }

  window.addEventListener('DOMContentLoaded', function () {
    $('btn-verificar').addEventListener('click', verificar);
    $('btn-preparar').addEventListener('click', preparar);
  });

  // ---- Atualização (#2085, S02) ------------------------------------------
  // A tela não decide se a atualização é possível nem o que herdar: chama
  // `setup_atualizacao_preparar` (que lê escolhas/checkpoint e grava o novo
  // checkpoint) e exibe `herdadas`, `divergencias` e o resumo. Segunda chamada
  // é idempotente (herdadas vazias), então "nada herdado" não é erro.

  const ROTULO_ETAPA = {
    idioma: 'Idioma',
    destino: 'Destino',
    preparacao: 'Preparação',
    inteligencia: 'Inteligência',
    identidade: 'Identidade',
    canal: 'Canal',
    teste_conversa: 'Teste de conversa',
  };

  function rotuloEtapa(etapa) {
    return ROTULO_ETAPA[etapa] || String(etapa);
  }

  function textoDivergencia(d) {
    const tipo = d && d.tipo;
    if (tipo === 'versao_diferente') {
      return (
        'A instalação registrada é ' + (d.registrada || 'desconhecida') +
        ' e a encontrada agora é ' + (d.encontrada || 'desconhecida') + '.'
      );
    }
    if (tipo === 'destino_ausente') {
      return 'A pasta do programa não está mais no disco.';
    }
    if (tipo === 'config_ausente') {
      return 'A configuração não foi encontrada no destino.';
    }
    if (tipo === 'processo_em_execucao') {
      return 'O Garra já está rodando: feche-o antes de atualizar.';
    }
    return 'Mudança não reconhecida: ' + String(tipo);
  }

  function pintarPreparo(preparo) {
    const herdadas = (preparo && preparo.herdadas) || [];
    const divergencias = (preparo && preparo.divergencias) || [];

    const listaHerdadas = $('preparo-herdadas');
    listaHerdadas.replaceChildren();
    for (const etapa of herdadas) {
      const li = document.createElement('li');
      li.textContent = rotuloEtapa(etapa);
      listaHerdadas.appendChild(li);
    }
    mostrar($('card-herdadas'), herdadas.length > 0);

    const listaDiv = $('preparo-divergencias');
    listaDiv.replaceChildren();
    for (const divergencia of divergencias) {
      const li = document.createElement('li');
      li.textContent = textoDivergencia(divergencia);
      listaDiv.appendChild(li);
    }
    mostrar($('card-divergencias'), divergencias.length > 0);

    texto(
      $('preparo-resumo'),
      herdadas.length > 0
        ? 'Pronto: a atualização não vai pedir ' + herdadas.map(rotuloEtapa).join(', ').toLowerCase() + ' de novo.'
        : 'A atualização já estava preparada; nada mudou desde a última leitura.',
    );
    mostrar($('preparo'), true);
  }

  function limparPreparo() {
    mostrar($('preparo'), false);
    mostrar($('preparar-erro'), false);
    texto($('preparar-erro'), '');
  }

  async function preparar() {
    const botao = $('btn-preparar');
    const status = $('preparar-status');
    limparPreparo();
    botao.disabled = true;
    mostrar(status, true);
    try {
      if (!window.__TAURI__ || !window.__TAURI__.core || !window.__TAURI__.core.invoke) {
        throw new Error('interface sem a ponte do aplicativo');
      }
      const resultado = await window.__TAURI__.core.invoke('setup_atualizacao_preparar');
      pintarPreparo(resultado || {});
    } catch (erro) {
      texto(
        $('preparar-erro'),
        'Não foi possível preparar a atualização: ' + (erro && erro.message ? erro.message : erro) +
          '. Tente de novo; se continuar, use o Garra da linha de comando.',
      );
      mostrar($('preparar-erro'), true);
    } finally {
      mostrar(status, false);
      botao.disabled = false;
    }
  }
})();
