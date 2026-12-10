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
  });
})();
