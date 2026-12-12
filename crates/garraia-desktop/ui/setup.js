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


  // ---- Garra Cloud (#2090, S07) -------------------------------------------
  // A tela não decide compatibilidade: recebe a vista do core e desenha.
  // Regra que os testes travam: "contrato incompatível" aparece com o texto de
  // atualizar o aplicativo e NUNCA como "Conectado" — tentar de novo não
  // resolve contrato velho, e o usuário não pode ficar num laço de reconexão.

  const ROTULO_NUVEM = {
    desconectado: 'Sem conexão',
    aguardando_navegador: 'Aguardando o navegador',
    aguardando_conta: 'Aguardando confirmação da conta',
    conectada: 'Conectado',
    expirado: 'Conexão expirada',
    cancelada: 'Conexão cancelada',
    indisponivel: 'Serviço indisponível',
    contrato_incompativel: 'Atualização necessária',
  };

  function pintarNuvem(vista) {
    const v = vista || {};
    const codigo = v.codigo || 'desconectado';
    const rotulo = ROTULO_NUVEM[codigo] || 'Estado desconhecido';
    texto($('nuvem-valor'), rotulo);
    texto($('nuvem-mensagem'), v.mensagem || '');
    const card = $('nuvem-card');
    card.classList.toggle('estado-ok', codigo === 'conectada');
    card.classList.toggle('estado-insuficiente', codigo === 'contrato_incompativel' || codigo === 'indisponivel');
    card.classList.toggle('estado-ausente', codigo === 'desconectado' || codigo === 'cancelada');
    mostrar($('nuvem-atualizar'), v.acao === 'atualizar_aplicativo');
  }

  async function lerNuvem() {
    const botao = $('btn-nuvem-atualizar');
    mostrar($('nuvem-erro'), false);
    texto($('nuvem-erro'), '');
    botao.disabled = true;
    try {
      if (!window.__TAURI__ || !window.__TAURI__.core || !window.__TAURI__.core.invoke) {
        throw new Error('interface sem a ponte do aplicativo');
      }
      const vista = await window.__TAURI__.core.invoke('setup_nuvem_estado');
      pintarNuvem(vista);
    } catch (erro) {
      texto(
        $('nuvem-erro'),
        'Não foi possível ler o estado da conexão: ' + (erro && erro.message ? erro.message : erro) + '.',
      );
      mostrar($('nuvem-erro'), true);
    } finally {
      botao.disabled = false;
    }
  }

  window.addEventListener('DOMContentLoaded', function () {
    $('btn-verificar').addEventListener('click', verificar);
    $('btn-preparar').addEventListener('click', preparar);
    $('btn-canais-resumo').addEventListener('click', resumoDosCanais);
    $('btn-canais-telegram-verificar').addEventListener('click', verificarBotDoTelegram);
    $('btn-nuvem-atualizar').addEventListener('click', lerNuvem);
    lerNuvem();
    carregarCanais();
  });

  // ---- Canais (#2091, S08) -----------------------------------------------
  // A tela nao decide canal nem estado: pede o picker ao core
  // (`setup_canais_opcoes`) e manda a selecao de volta
  // (`setup_canais_resumo`). Regras travadas pelos testes:
  //   1. o chat do app aparece marcado e nao pode ser desmarcado — ele nunca
  //      depende de token nem de pareamento;
  //   2. canal escolhido aparece como "Pendente", NUNCA como "Conversa
  //      aprovada": escolher nao e conectar, e conectar nao e aprovar;
  //   3. falha do comando vira mensagem acionavel e o botao volta a funcionar.

  const ROTULO_CANAL = {
    chat_local: 'Chat do aplicativo',
    telegram: 'Telegram',
    whatsapp: 'WhatsApp',
  };

  const DETALHE_CANAL = {
    chat_local: 'Sempre disponível, não precisa de conta.',
    telegram: 'Precisa de um bot seu no Telegram.',
    whatsapp: 'Precisa parear um número.',
  };

  const ROTULO_ESTADO_CANAL = {
    nao_configurado: 'Não configurado',
    pendente: 'Pendente',
    conectado: 'Conectado, falta a conversa',
    conversa_aprovada: 'Conversa aprovada',
  };

  function rotuloCanal(id) {
    return ROTULO_CANAL[id] || String(id);
  }

  function renderizarOpcoes(picker) {
    const lista = $('canais-opcoes');
    lista.replaceChildren();
    const opcoes = (picker && picker.opcoes) || [];
    for (const opcao of opcoes) {
      const li = document.createElement('li');
      const label = document.createElement('label');
      const caixa = document.createElement('input');
      caixa.type = 'checkbox';
      caixa.value = opcao.id;
      caixa.checked = Boolean(opcao.inicial);
      caixa.disabled = Boolean(opcao.inicial);
      caixa.dataset.testid = 'canal-' + opcao.id;
      const nome = document.createElement('span');
      nome.textContent = rotuloCanal(opcao.id);
      const detalhe = document.createElement('span');
      detalhe.className = 'detalhe';
      detalhe.textContent = DETALHE_CANAL[opcao.id] || '';
      label.append(caixa, nome, detalhe);
      li.appendChild(label);
      lista.appendChild(li);
    }
    mostrar(lista, opcoes.length > 0);
  }

  function selecionados() {
    const caixas = $('canais-opcoes').querySelectorAll('input[type="checkbox"]');
    const ids = [];
    for (const caixa of caixas) {
      if (caixa.checked) ids.push(caixa.value);
    }
    return ids;
  }

  function pintarResumo(resumo) {
    const linhas = (resumo && resumo.linhas) || [];
    const lista = $('canais-linhas');
    lista.replaceChildren();
    for (const linha of linhas) {
      const li = document.createElement('li');
      const nome = document.createElement('span');
      nome.textContent = rotuloCanal(linha.canal);
      const estado = document.createElement('span');
      estado.className = linha.estado === 'pendente' ? 'estado estado-pendente' : 'estado';
      estado.dataset.estado = linha.estado;
      estado.textContent = ROTULO_ESTADO_CANAL[linha.estado] || String(linha.estado);
      li.append(nome, estado);
      lista.appendChild(li);
    }
    let mensagem;
    if (resumo && resumo.so_chat_local) {
      mensagem = 'Tudo pronto: o Garra fica só no chat do aplicativo.';
    } else if (resumo && resumo.tem_pendencia) {
      mensagem = 'Ainda falta conectar os canais marcados antes de aprovar esta etapa.';
    } else {
      mensagem = 'Nenhum canal externo escolhido.';
    }
    texto($('canais-pendencia'), mensagem);
    mostrar($('canais-resumo'), true);
  }

  async function carregarCanais() {
    const status = $('canais-status');
    mostrar(status, true);
    try {
      if (!window.__TAURI__ || !window.__TAURI__.core || !window.__TAURI__.core.invoke) {
        throw new Error('interface sem a ponte do aplicativo');
      }
      const picker = await window.__TAURI__.core.invoke('setup_canais_opcoes');
      renderizarOpcoes(picker || {});
    } catch (erro) {
      texto(
        $('canais-erro'),
        'Não foi possível listar os canais: ' + (erro && erro.message ? erro.message : erro) + '.',
      );
      mostrar($('canais-erro'), true);
    } finally {
      mostrar(status, false);
    }
  }

  async function resumoDosCanais() {
    const botao = $('btn-canais-resumo');
    mostrar($('canais-erro'), false);
    texto($('canais-erro'), '');
    mostrar($('canais-resumo'), false);
    botao.disabled = true;
    try {
      if (!window.__TAURI__ || !window.__TAURI__.core || !window.__TAURI__.core.invoke) {
        throw new Error('interface sem a ponte do aplicativo');
      }
      const resumo = await window.__TAURI__.core.invoke('setup_canais_resumo', {
        escolhidos: selecionados(),
      });
      pintarResumo(resumo || {});
    } catch (erro) {
      texto(
        $('canais-erro'),
        'Não foi possível ler o resumo dos canais: ' + (erro && erro.message ? erro.message : erro) + '.',
      );
      mostrar($('canais-erro'), true);
    } finally {
      botao.disabled = false;
    }
  }

  // ---- Bot do Telegram (#2091, S86) --------------------------------------
  // A tela nao valida o token: manda para `setup_canais_verificar_telegram`
  // (getMe real na casca) e mostra o @usuario do bot confirmado. Regra travada
  // pelos testes: o token digitado nunca volta para a tela — nem no sucesso,
  // nem na mensagem de falha.

  async function verificarBotDoTelegram() {
    const botao = $('btn-canais-telegram-verificar');
    const campo = $('canais-telegram-token');
    const token = String(campo.value || '').trim();
    mostrar($('canais-telegram-erro'), false);
    texto($('canais-telegram-erro'), '');
    mostrar($('canais-telegram-resultado'), false);
    if (!token) {
      texto($('canais-telegram-erro'), 'Informe o token do bot antes de verificar.');
      mostrar($('canais-telegram-erro'), true);
      return;
    }
    botao.disabled = true;
    try {
      if (!window.__TAURI__ || !window.__TAURI__.core || !window.__TAURI__.core.invoke) {
        throw new Error('interface sem a ponte do aplicativo');
      }
      const bot = await window.__TAURI__.core.invoke('setup_canais_verificar_telegram', {
        token: token,
      });
      const usuario = bot && bot.usuario ? String(bot.usuario) : '';
      texto($('canais-telegram-bot'), usuario ? 'Bot @' + usuario + ' confirmado.' : 'Bot confirmado.');
      mostrar($('canais-telegram-resultado'), true);
    } catch (erro) {
      texto(
        $('canais-telegram-erro'),
        'Não foi possível verificar o token: ' + (erro && erro.message ? erro.message : erro) + '.',
      );
      mostrar($('canais-telegram-erro'), true);
    } finally {
      botao.disabled = false;
    }
  }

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

  // ---- Download do artefato (#2085, S02) ---------------------------------
  // A tela não monta URL nem checksum: recebe o pedido do fluxo do Setup e
  // chama `setup_download_iniciar`. O progresso chega pelo evento
  // `setup://download`; cancelar usa `setup_download_cancelar` e deixa claro
  // que o parcial fica para a próxima tentativa. Falha mostra a mensagem e a
  // ação do core (ex.: liberar espaço), nunca um "erro inesperado".

  let baixando = false;

  function bytes(valor) {
    const n = Number(valor) || 0;
    if (n < 1000) return n + ' B';
    if (n < 1e6) return (n / 1e3).toFixed(1) + ' kB';
    if (n < 1e9) return (n / 1e6).toFixed(1) + ' MB';
    return (n / 1e9).toFixed(1) + ' GB';
  }

  function pintarProgresso(baixados, total) {
    const t = Number(total) || 0;
    const b = Number(baixados) || 0;
    const pct = t > 0 ? Math.min(100, Math.round((b * 100) / t)) : 0;
    texto($('download-texto'), bytes(b) + ' de ' + bytes(t) + ' (' + pct + '%)');
    $('download-barra').value = pct;
  }

  function mostrarErroDownload(mensagem, acao, baixados, total) {
    texto(
      $('download-erro'),
      mensagem + (acao ? ' — ' + acao + '.' : '.'),
    );
    mostrar($('download-erro'), true);
    if (baixados != null && total != null) pintarProgresso(baixados, total);
  }

  async function cancelarDownload() {
    if (!baixando) return;
    const botao = $('btn-download-cancelar');
    botao.disabled = true;
    texto($('download-status'), 'Cancelando o download; o que já veio fica para a próxima tentativa…');
    mostrar($('download-status'), true);
    try {
      if (!window.__TAURI__ || !window.__TAURI__.core || !window.__TAURI__.core.invoke) {
        throw new Error('interface sem a ponte do aplicativo');
      }
      await window.__TAURI__.core.invoke('setup_download_cancelar');
    } catch (erro) {
      mostrarErroDownload(
        'Não foi possível cancelar: ' + (erro && erro.message ? erro.message : erro),
        'feche a janela e abra o Garra de novo',
      );
    }
  }

  async function iniciarDownload(pedido) {
    const botao = $('btn-download-cancelar');
    baixando = true;
    mostrar($('download'), true);
    mostrar($('download-erro'), false);
    texto($('download-erro'), '');
    mostrar(botao, true);
    botao.disabled = false;
    pintarProgresso(0, (pedido && pedido.total) || 0);
    texto($('download-status'), 'Baixando o artefato oficial…');
    mostrar($('download-status'), true);
    try {
      if (!window.__TAURI__ || !window.__TAURI__.core || !window.__TAURI__.core.invoke) {
        throw new Error('interface sem a ponte do aplicativo');
      }
      const vista = await window.__TAURI__.core.invoke('setup_download_iniciar', pedido || {});
      baixando = false;
      mostrar(botao, false);
      pintarProgresso(vista && vista.bytes, vista && vista.total);
      const partes = ['Download ' + (vista && vista.verificado ? 'verificado' : 'concluído')];
      if (vista && vista.retomou) partes.push('retomado do parcial');
      texto($('download-status'), partes.join(' · '));
    } catch (erro) {
      baixando = false;
      const vista = erro && typeof erro === 'object' ? erro : {};
      mostrarErroDownload(
        'O download falhou: ' + (vista.mensagem || (erro && erro.message) || String(erro)),
        vista.acao,
        vista.bytes,
        vista.total,
      );
      texto($('download-status'), 'Download interrompido.');
      botao.disabled = false;
    }
  }

  window.setupDownloadIniciar = iniciarDownload;

  // ---- Artefato oficial (#2085, S94) -------------------------------------
  // A tela não monta URL nem checksum: pede o pedido da release ao core
  // (`setup_download_resolver`) e decide SÓ onde salvar, a partir das escolhas
  // gravadas. Sem destino escolhido nada vai para a rede; o download recebe o
  // parcial ao lado do destino para retomar de onde parou.

  function sha256Curto(sha) {
    const s = String(sha || '').toLowerCase();
    return s.length > 12 ? s.slice(0, 12) + '…' : s;
  }

  function caminhosDoArtefato(escolhas, asset) {
    const programa = escolhas && escolhas.destino && escolhas.destino.programa;
    if (!programa) {
      throw new Error('o destino da instalação ainda não foi escolhido no Setup');
    }
    const raiz = String(programa).replace(/[\\/]+$/, '');
    const destino = raiz + '/' + asset;
    return { destino: destino, parcial: destino + '.part' };
  }

  async function resolverArtefato() {
    const botao = $('btn-download-resolver');
    botao.disabled = true;
    mostrar($('download-erro'), false);
    texto($('download-erro'), '');
    try {
      if (!window.__TAURI__ || !window.__TAURI__.core || !window.__TAURI__.core.invoke) {
        throw new Error('interface sem a ponte do aplicativo');
      }
      const escolhas = await window.__TAURI__.core.invoke('setup_escolhas_ler');
      const programa = escolhas && escolhas.destino && escolhas.destino.programa;
      if (!programa) {
        throw new Error('o destino da instalação ainda não foi escolhido no Setup');
      }
      const pedido = await window.__TAURI__.core.invoke('setup_download_resolver');
      const asset = pedido && pedido.asset;
      if (!asset) {
        throw new Error('a release não informou o arquivo desta plataforma');
      }
      const caminhos = caminhosDoArtefato(escolhas, asset);
      texto(
        $('download-artefato-texto'),
        asset + ' · ' + bytes(pedido.total) + ' · sha256 ' + sha256Curto(pedido.sha256),
      );
      mostrar($('download-artefato'), true);
      await iniciarDownload({
        url: pedido.url,
        parcial: caminhos.parcial,
        destino: caminhos.destino,
        total: pedido.total,
        sha256: pedido.sha256,
      });
    } catch (erro) {
      mostrarErroDownload(
        'Não foi possível obter o artefato oficial: ' +
          (erro && erro.message ? erro.message : erro),
        'verifique sua conexão e tente de novo',
      );
    } finally {
      botao.disabled = false;
    }
  }

  function ligarDownload() {
    const botao = $('btn-download-cancelar');
    botao.addEventListener('click', cancelarDownload);
    $('btn-download-resolver').addEventListener('click', resolverArtefato);
    if (window.__TAURI__ && window.__TAURI__.event && window.__TAURI__.event.listen) {
      window.__TAURI__.event.listen('setup://download', function (evento) {
        const p = (evento && evento.payload) || {};
        pintarProgresso(p.baixados, p.total);
      });
    }
  }

  window.addEventListener('DOMContentLoaded', ligarDownload);
})();
