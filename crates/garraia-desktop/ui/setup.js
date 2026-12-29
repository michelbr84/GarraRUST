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
 * #2086/S03: TODA a copia da tela vem de `idioma.js` (EN, PT-BR, ES, FR) e o
 * idioma escolhido mora em `Escolhas.idioma` no core — a tela so le/grava por
 * `setup_escolhas_ler`/`setup_escolhas_gravar`. Trocar a lingua NAO apaga o
 * resultado ja exibido: o que estava na tela e repintado com os rotulos novos.
 *
 * Script externo por causa da CSP `script-src 'self'` do app (#1636 F3).
 */
(function () {
  'use strict';

  const GIB = 1024 * 1024 * 1024;

  function t(chave, valores) {
    return window.GarraIdioma ? window.GarraIdioma.t(chave, valores) : chave;
  }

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

  function ponte() {
    if (!window.__TAURI__ || !window.__TAURI__.core || !window.__TAURI__.core.invoke) {
      throw new Error(t('erro_sem_ponte'));
    }
    return window.__TAURI__.core.invoke;
  }

  function mensagem(erro) {
    return erro && erro.message ? erro.message : String(erro);
  }

  // ---- Idioma (#2086/S03) ---------------------------------------------------
  // O core e a fonte da verdade: `Escolhas.idioma`. O rascunho em localStorage
  // so evita o "flash" no idioma errado antes do IPC responder, e nunca
  // sobrescreve o que o core ja respondeu.

  const CHAVE_RASCUNHO = 'garra-setup-idioma';
  let escolhasLidas = null;
  // A pessoa trocou o idioma no seletor antes da leitura do core voltar: a
  // leitura em voo nao pode desfazer essa escolha (#2195, revisao).
  let trocouManualmente = false;

  function idiomaValido(valor) {
    const lista = window.GarraIdioma ? window.GarraIdioma.idiomas : [];
    return lista.indexOf(valor) >= 0;
  }

  function aplicarIdioma(idioma) {
    if (!window.GarraIdioma) return;
    if (!idiomaValido(idioma)) idioma = 'pt_br';
    $('setup-idioma').value = idioma;
    window.GarraIdioma.definir(idioma, document);
    try {
      window.localStorage.setItem(CHAVE_RASCUNHO, idioma);
    } catch (_) {
      // localStorage bloqueado nao impede a tela de funcionar.
    }
  }

  async function lerIdiomaDoCore() {
    try {
      const invoke = ponte();
      const escolhas = await invoke('setup_escolhas_ler');
      if (escolhas) {
        escolhasLidas = escolhas;
        if (trocouManualmente) {
          // A escolha feita durante a leitura vence; grava-a agora que o
          // objeto inteiro das escolhas e conhecido.
          await gravarIdiomaNoCore($('setup-idioma').value);
        } else if (idiomaValido(escolhas.idioma)) {
          aplicarIdioma(escolhas.idioma);
        }
      }
    } catch (_) {
      // Sem escolhas gravadas (Setup nunca abriu) ou casca ausente: fica o
      // idioma do rascunho local.
    }
  }

  async function gravarIdiomaNoCore(idioma) {
    if (!escolhasLidas) return false;
    const novas = Object.assign({}, escolhasLidas, { idioma: idioma });
    if (novas.idioma === escolhasLidas.idioma) return false;
    const invoke = ponte();
    await invoke('setup_escolhas_gravar', { escolhas: novas });
    escolhasLidas = novas;
    return true;
  }

  function aoEscolherIdioma() {
    const idioma = $('setup-idioma').value;
    trocouManualmente = true;
    aplicarIdioma(idioma);
    // A gravacao no core e cosmetica: falhar aqui nunca trava a tela.
    gravarIdiomaNoCore(idioma).catch(function (erro) {
      console.error('setup.js: nao gravou o idioma nas escolhas', erro);
    });
  }

  // ---- Verificar computador (#2088/S05) ------------------------------------

  function rotuloCapacidade(estado) {
    switch (estado) {
      case 'ok':
        return t('cap_ok');
      case 'ausente':
        return t('cap_ausente');
      case 'insuficiente':
        return t('cap_insuficiente');
      default:
        return t('cap_desconhecida');
    }
  }

  function rotuloNivel(nivel) {
    switch (nivel) {
      case 'recomendado':
        return t('nivel_recomendado');
      case 'possivel':
        return t('nivel_possivel');
      case 'insuficiente':
        return t('nivel_insuficiente');
      default:
        return t('nivel_desconhecido');
    }
  }

  /** Pinta um card de dimensão (cpu/gpu/disco) com rótulo + detalhe do core. */
  function pintarCampo(nome, campo) {
    const card = $('card-' + nome);
    const estado = (campo && campo.estado) || 'desconhecida';
    card.classList.remove(
      'estado-ok', 'estado-ausente', 'estado-insuficiente', 'estado-desconhecida',
    );
    card.classList.add('estado-' + estado);
    texto($('diag-' + nome + '-valor'), rotuloCapacidade(estado));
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
      texto(detalhe, t('mem_detalhe_ok'));
    } else {
      texto(valor, t('cap_desconhecida'));
      texto(detalhe, t('mem_detalhe_ausente'));
    }
  }

  function pintarRecomendacao(diag) {
    const rec = diag.recomendacao;
    if (!rec || !rec.modelo) {
      texto($('diag-recomendacao-valor'), t('rec_nenhum'));
      texto($('diag-recomendacao-detalhe'), t('rec_nenhum_detalhe'));
      $('diag-motivos').replaceChildren();
      return;
    }
    texto($('diag-recomendacao-valor'), rec.modelo.nome);
    const nivel = rotuloNivel(rec.nivel);
    texto(
      $('diag-recomendacao-detalhe'),
      nivel + ' · ~' + gib(rec.modelo.tamanho_bytes) + ' ' + t('rec_detalhe_baixar') + ' · ' +
        rec.modelo.contexto_tokens + ' ' + t('rec_detalhe_contexto') + ' · ' + rec.modelo.licenca,
    );
    const lista = $('diag-motivos');
    lista.replaceChildren();
    for (const motivo of rec.motivos || []) {
      const li = document.createElement('li');
      li.textContent = motivo;
      lista.appendChild(li);
    }
  }

  let ultimoDiagnostico = null;
  let ultimoErroVerificar = null;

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
    ultimoDiagnostico = null;
    ultimoErroVerificar = null;
    botao.disabled = true;
    mostrar(status, true);
    try {
      const invoke = ponte();
      const diag = await invoke('setup_verificar_computador');
      ultimoDiagnostico = diag || {};
      pintar(ultimoDiagnostico);
      botao.textContent = t('btn_verificar_novo');
    } catch (erro) {
      ultimoErroVerificar = mensagem(erro);
      texto($('verificar-erro'), t('erro_verificar', { msg: ultimoErroVerificar }));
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

  function rotuloNuvem(codigo) {
    switch (codigo) {
      case 'desconectado':
        return t('nuvem_desconectado');
      case 'aguardando_navegador':
      case 'navegador_indisponivel':
        // O login continua esperando; so quem abre o link mudou (#2090).
        return t('nuvem_aguardando_navegador');
      case 'aguardando_conta':
        return t('nuvem_aguardando_conta');
      case 'conectada':
        return t('nuvem_conectada');
      case 'expirado':
        return t('nuvem_expirado');
      case 'cancelada':
        return t('nuvem_cancelada');
      case 'indisponivel':
        return t('nuvem_indisponivel');
      case 'contrato_incompativel':
        return t('nuvem_contrato');
      case 'conta_diferente_exige_desconectar':
        return t('nuvem_conta_diferente');
      case 'outra_instancia_exige_confirmacao':
        return t('nuvem_outra_instancia');
      case 'logout_nao_persistido':
        // O logout valeu neste aplicativo, mas a copia no cofre ficou la:
        // reabrir o app restauraria a sessao. Nao pode ler como "sem conexao".
        return t('nuvem_logout_nao_persistido');
      case 'conectada_nao_persistida':
        // A sessao VALE neste aplicativo, mas nao esta no cofre: fechar o app
        // a perde. "Estado desconhecido" esconderia uma sessao viva (#2090).
        return t('nuvem_conectada_nao_persistida');
      default:
        return t('nuvem_desconhecido');
    }
  }

  // O serviço ainda não publica o login (#2090): a tela mostra "Em breve" e
  // não lê nem abre conexão. Quando ele publicar, basta trocar para `true`.
  const NUVEM_DISPONIVEL = false;

  let ultimaNuvem = null;

  function pintarNuvem(vista) {
    const v = vista || {};
    const codigo = v.codigo || 'desconectado';
    texto($('nuvem-valor'), rotuloNuvem(codigo));
    // A mensagem do core vem no idioma gravado nas escolhas; nao traduzimos
    // texto de diagnostico alheio (evita inventar traducao de erro tecnico).
    texto($('nuvem-mensagem'), v.mensagem || '');
    const card = $('nuvem-card');
    card.classList.toggle('estado-ok', codigo === 'conectada');
    card.classList.toggle('estado-insuficiente', codigo === 'contrato_incompativel' || codigo === 'indisponivel' || codigo === 'logout_nao_persistido' || codigo === 'conectada_nao_persistida');
    card.classList.toggle('estado-ausente', codigo === 'desconectado' || codigo === 'cancelada');
    mostrar($('nuvem-atualizar'), v.acao === 'atualizar_aplicativo');
    // "Desconectar / trocar de conta" so faz sentido com uma conta conectada:
    // oferecer antes disso seria um botao que nao tem o que encerrar.
    // A recusa por outra conta (#2090, S26) tambem tem sessao montada: o
    // botao e a saida que o core pede (`acao: desconectar`).
    // `logout_nao_persistido` (#2090, S110): a memoria ja esta limpa mas a
    // copia do cofre segue la e a propria mensagem pede "saia de novo" depois
    // de resolver o cofre. O core (`Sessao::logout`) e idempotente, entao o
    // botao repete o logout e apaga a copia quando o cofre abrir; escondido,
    // o pedido da mensagem nao tem como ser atendido.
    mostrar(
      $('btn-nuvem-desconectar'),
      codigo === 'conectada' ||
        codigo === 'logout_nao_persistido' ||
        v.acao === 'desconectar',
    );
    // "Conectar ao Garra Cloud" aparece quando o core pede a abertura do login
    // (desconectado/expirado/cancelado/recusado com "recomecar"). Incompatível
    // pede atualizar o aplicativo, não reconectar: tentar de novo não resolve.
    // `abrir_link` também deixa reconectar: um novo clique troca o login pendente por outro (outra porta/estado).
    mostrar(
      $('btn-nuvem-conectar'),
      v.acao === 'abrir_link' ||
        v.acao === 'conectar' ||
        v.acao === 'recomecar' ||
        v.acao === 'tentar_de_novo',
    );
    // Falha do navegador (#2090): o core manda `acao: abrir_link` e a mensagem
    // pede "abra o link da conexão você mesmo". O link é o mesmo que iria ao
    // navegador; sem mostrá-lo, a instrução não tem como ser cumprida. O campo
    // é exclusivo desta ação e some quando a vista não é dela (não fica link
    // velho na tela).
    const urlAbrir = typeof v.url_abrir === 'string' && v.url_abrir !== '' ? v.url_abrir : '';
    const pedirLink = v.acao === 'abrir_link' && urlAbrir !== '';
    mostrar($('nuvem-link-bloco'), pedirLink);
    mostrar($('nuvem-link'), pedirLink);
    $('nuvem-link').value = pedirLink ? urlAbrir : '';
    // A recusa `outra_instancia_exige_confirmacao` pede um gesto explícito: o
    // core guardou a autorização recusada, e este botão confirma exatamente
    // ela (`setup_nuvem_confirmar`). Sem o gesto, o aviso não tem como ser
    // atendido e o usuário fica preso.
    mostrar($('btn-nuvem-confirmar-instancia'), v.acao === 'confirmar_outra_instancia');
    // "Concluir conexão" só aparece no estado em que o login já voltou e falta
    // provar a sessão (#2090, S106): é o gesto que o core pede com
    // `acao: concluir_conexao`. Sem ele a conta ficava `AguardandoConta` para
    // sempre — a tela não tinha como pedir a conclusão.
    // `conectada_nao_persistida` (#2090, S111): a sessão vale mas não está no
    // cofre; concluir de novo prova e grava assim que o cofre abrir — é o
    // gesto que atende o "libere o cofre e conecte de novo" da mensagem.
    mostrar(
      $('btn-nuvem-concluir'),
      v.acao === 'concluir_conexao' || codigo === 'conectada_nao_persistida',
    );
    // O que sera confirmado (#2090, S107): o core manda a conta, a instancia e
    // os modelos que o servico autorizou. Sem isso a etapa pedia para
    // confirmar o que o usuario nao via. Sem dado, o bloco fica oculto — a
    // tela nao inventa conta.
    const confirmacao = v.confirmacao;
    const temConfirmacao =
      !!confirmacao && typeof confirmacao.conta === 'string' && confirmacao.conta !== '';
    mostrar($('nuvem-confirmacao'), temConfirmacao);
    texto(
      $('nuvem-confirmacao'),
      temConfirmacao
        ? t('nuvem_confirmacao', {
            conta: confirmacao.conta,
            instancia: confirmacao.instancia,
            modelos: (confirmacao.modelos || []).join(', '),
          })
        : '',
    );
    // Ate quando a sessao vale (#2090, S108): o core manda o instante de
    // vencimento so quando ha sessao provada. Sem esse campo a tela nao
    // inventa validade nem oferece renovar o que nao existe; com ele, o
    // usuario ve o prazo e renova pelo gesto antes de vencer — antes disso a
    // expiracao so aparecia quando ja tinha acontecido.
    const minutos = minutosDeNuvem(v);
    const temPrazo = minutos !== null && minutos > 0;
    mostrar($('nuvem-prazo'), temPrazo);
    texto($('nuvem-prazo'), temPrazo ? t('nuvem_prazo', { minutos }) : '');
    mostrar($('btn-nuvem-renovar'), temPrazo);
  }

  // Minutos ate o vencimento da sessao conectada, ou `null` quando nao ha
  // prazo informado. Mesma conta do pareamento do Telegram: arredonda para
  // cima para nunca anunciar menos tempo do que o core deu.
  function minutosDeNuvem(v) {
    if (!v || v.estado !== 'conectada' || typeof v.expira_em !== 'number') return null;
    const falta = v.expira_em - Math.floor(Date.now() / 1000);
    if (!Number.isFinite(falta)) return null;
    return falta > 0 ? Math.ceil(falta / 60) : 0;
  }

  // Renova a sessao Cloud e regrava o prazo no cofre (#2090, S108). O core so
  // renova sessao conectada e persistivel; a recusa volta como codigo e a tela
  // rele o estado real em vez de fingir que estendeu.
  async function renovarNuvem() {
    const invoke = ponte();
    const botao = $('btn-nuvem-renovar');
    mostrar($('nuvem-erro'), false);
    texto($('nuvem-erro'), '');
    botao.disabled = true;
    try {
      const vista = await invoke('setup_nuvem_renovar');
      pintarNuvem(vista);
    } catch (erro) {
      texto($('nuvem-erro'), t('nuvem_renovar_falhou', { msg: mensagem(erro) }));
      mostrar($('nuvem-erro'), true);
      try {
        pintarNuvem(await invoke('setup_nuvem_estado'));
      } catch (_) {
        // Sem estado, o erro acima ja diz o que aconteceu.
      }
    } finally {
      botao.disabled = false;
    }
  }

  // Conclui o vínculo Cloud (#2090, S105/S106): o core prova a sessão com a
  // identidade que o serviço autorizou e grava no cofre. A tela não manda
  // modelo nem instância — ela não os tem; só desenha o que voltar.
  async function concluirNuvem() {
    const botao = $('btn-nuvem-concluir');
    mostrar($('nuvem-erro'), false);
    texto($('nuvem-erro'), '');
    botao.disabled = true;
    try {
      const invoke = ponte();
      const vista = await invoke('setup_nuvem_concluir');
      ultimaNuvem = vista || {};
      pintarNuvem(ultimaNuvem);
    } catch (erro) {
      const recusa = erro && typeof erro === 'object' && typeof erro.codigo === 'string';
      if (recusa) {
        ultimaNuvem = erro;
        pintarNuvem(ultimaNuvem);
      }
      const msg = recusa ? erro.mensagem || erro.codigo : mensagem(erro);
      texto($('nuvem-erro'), t('erro_nuvem_conectar', { msg }));
      mostrar($('nuvem-erro'), true);
    } finally {
      botao.disabled = false;
    }
  }

  async function lerNuvem() {
    const botao = $('btn-nuvem-atualizar');
    mostrar($('nuvem-erro'), false);
    texto($('nuvem-erro'), '');
    botao.disabled = true;
    try {
      const invoke = ponte();
      const vista = await invoke('setup_nuvem_estado');
      ultimaNuvem = vista || {};
      pintarNuvem(ultimaNuvem);
    } catch (erro) {
      texto($('nuvem-erro'), t('erro_nuvem', { msg: mensagem(erro) }));
      mostrar($('nuvem-erro'), true);
    } finally {
      botao.disabled = false;
    }
  }

  // Logout/troca de conta (#2090): o core encerra a conexao e descarta um
  // retorno tardio do navegador; a tela redesenha o que o core devolveu.
  async function desconectarNuvem() {
    const botao = $('btn-nuvem-desconectar');
    mostrar($('nuvem-erro'), false);
    texto($('nuvem-erro'), '');
    botao.disabled = true;
    try {
      const invoke = ponte();
      const vista = await invoke('setup_nuvem_desconectar');
      ultimaNuvem = vista || {};
      pintarNuvem(ultimaNuvem);
    } catch (erro) {
      texto($('nuvem-erro'), t('erro_nuvem', { msg: mensagem(erro) }));
      mostrar($('nuvem-erro'), true);
    } finally {
      botao.disabled = false;
    }
  }

  // ---- Credencial protegida (#2087, S04) -----------------------------------
  // A tela não lê segredo nenhum: recebe a vista do core (estado, código,
  // mensagem, ação) e desenha. Regra que os testes travam: chaveiro trancado,
  // ausente ou sem permissão nunca aparece como "credencial guardada" — o
  // chaveiro decide antes do estado da credencial.

  // ---- Migração do config.yml legado no início (#2087, S04-n) --------------
  // O runtime lia as chaves de provedor do `config.yml`; no início do Setup elas
  // vão para o cofre do alvo antes de a tela pedir credencial. A chamada é
  // automática e única: `sem_legado` (arquivo ausente, já migrado ou sem chave)
  // não vira aviso. Falha (cofre trancado etc.) mostra o motivo do core — sem
  // segredo na mensagem — e libera nova tentativa, segura depois de desbloquear:
  // a passada seguinte relê o arquivo já conferido.
  let ultimaMigracao = null;

  function pintarMigracao(resultado) {
    const r = resultado || {};
    ultimaMigracao = r;
    // `config_alheia` (#2087, S04-ad): o config.yml da pasta e de OUTRA
    // instalacao. Nada foi importado e o arquivo dele esta intacto — dizer isso
    // e o oposto de um aviso de falha, e a tela nao pode prometer importacao.
    const alheia = r.estado === 'config_alheia';
    const migrado = r.estado === 'migrado';
    mostrar($('credenciais-migracao'), migrado || alheia);
    if (alheia) {
      texto(
        $('credenciais-migracao-valor'),
        t('cred_migracao_config_alheia', { versao: String(r.versao || '') }),
      );
      $('credenciais-migracao-chaves').textContent = '';
      mostrar($('credenciais-migracao-chaves'), false);
      mostrar($('credenciais-migracao-detalhe'), false);
      texto($('credenciais-migracao-detalhe'), '');
      return;
    }
    if (!migrado) return;
    const gravados = Array.isArray(r.gravados) ? r.gravados : [];
    texto($('credenciais-migracao-valor'), t('cred_migracao_importadas', { n: gravados.length }));
    const lista = $('credenciais-migracao-chaves');
    lista.textContent = '';
    for (const nome of gravados) {
      const li = document.createElement('li');
      li.textContent = String(nome);
      lista.appendChild(li);
    }
    mostrar(lista, gravados.length > 0);
    const presentes = Array.isArray(r.ja_presentes) ? r.ja_presentes : [];
    mostrar($('credenciais-migracao-detalhe'), presentes.length > 0);
    texto(
      $('credenciais-migracao-detalhe'),
      presentes.length > 0 ? t('cred_migracao_ja_presentes', { nomes: presentes.join(', ') }) : '',
    );
  }

  async function migrarLegado() {
    const botao = $('btn-credenciais-migrar');
    mostrar($('credenciais-migracao-erro'), false);
    texto($('credenciais-migracao-erro'), '');
    botao.disabled = true;
    try {
      const invoke = ponte();
      const resultado = await invoke('setup_credenciais_migrar_legado');
      pintarMigracao(resultado);
      mostrar(botao, false);
      return true;
    } catch (erro) {
      pintarMigracao(null);
      texto(
        $('credenciais-migracao-erro'),
        t('erro_credenciais_migracao', { msg: mensagem(erro) }),
      );
      mostrar($('credenciais-migracao-erro'), true);
      mostrar(botao, true);
      return false;
    } finally {
      botao.disabled = false;
    }
  }

  function rotuloCredenciais(codigo) {
    switch (codigo) {
      case 'cofre_bloqueado':
        return t('cred_cofre_bloqueado');
      case 'cofre_ausente':
        return t('cred_cofre_ausente');
      case 'cofre_sem_permissao':
        return t('cred_cofre_sem_permissao');
      case 'credencial_configurada':
        return t('cred_credencial_configurada');
      case 'credencial_expirada':
        return t('cred_credencial_expirada');
      case 'credencial_nao_configurada':
        return t('cred_credencial_nao_configurada');
      case 'credencial_ilegivel':
        return t('cred_credencial_ilegivel');
      case 'credencial_restauravel':
        return t('cred_credencial_restauravel');
      case 'cofre_da_sessao_do_usuario':
        return t('cred_cofre_sessao_usuario');
      default:
        return t('cred_desconhecido');
    }
  }

  let ultimaCredencial = null;

  function pintarCredenciais(vista) {
    const v = vista || {};
    const codigo = v.codigo || 'credencial_nao_configurada';
    texto($('credenciais-valor'), rotuloCredenciais(codigo));
    // A mensagem é do core: não traduzimos diagnóstico técnico alheio.
    texto($('credenciais-mensagem'), v.mensagem || '');
    const card = $('credenciais-card');
    card.classList.toggle('estado-ok', codigo === 'credencial_configurada');
    card.classList.toggle(
      'estado-insuficiente',
      codigo === 'cofre_sem_permissao' ||
        codigo === 'credencial_expirada' ||
        codigo === 'credencial_ilegivel',
    );
    card.classList.toggle(
      'estado-ausente',
      codigo === 'cofre_bloqueado' ||
        codigo === 'cofre_ausente' ||
        codigo === 'cofre_da_sessao_do_usuario' ||
        codigo === 'credencial_nao_configurada',
    );
    // Esta fatia só lê o estado. `coletar_valor` é a promessa do core de que há
    // onde gravar; dizer isso evita um botão que não faz nada.
    mostrar($('credenciais-coletar'), v.coletar_valor === true);
    // Senha da alternativa própria (#2087, S04-j): o campo só aparece onde ele
    // abre alguma coisa — cofre próprio **bloqueado**. No chaveiro do SO o
    // desbloqueio é o diálogo do sistema, e um campo de senha ali mentiria.
    const pedeSenha = v.alternativa === true && codigo === 'cofre_bloqueado';
    mostrar($('credenciais-alternativa'), pedeSenha);
    mostrar($('btn-credenciais-desbloquear'), pedeSenha);
    // Cópia confirmada (#2087, S04-ab): o core só devolve `restaurar_backup`
    // quando o cofre está disponível e a cópia foi lida — o botão nunca aparece
    // como promessa vazia. O rótulo do estado já diz que a cópia existe.
    mostrar($('btn-credenciais-restaurar'), v.acao_codigo === 'restaurar_backup');
    // Diálogo do chaveiro do SO (#2087, S04-y): o cofre do serviço trancado
    // pede o prompt do sistema. A alternativa própria fica com o campo de
    // senha, e um cofre ausente/sem permissão não tem diálogo a abrir.
    const pedeGrafico =
      v.alternativa !== true &&
      codigo === 'cofre_bloqueado' &&
      v.acao_codigo === 'desbloquear_grafico';
    mostrar($('btn-credenciais-desbloquear-so'), pedeGrafico);
    if (!pedeGrafico) {
      texto($('credenciais-so-status'), '');
      mostrar($('credenciais-so-status'), false);
    }
  }

  // Código estável do core -> chave de texto. Erro desconhecido não vira
  // "senha errada": mostra o texto genérico com o código entre parênteses.
  function rotuloFalhaSenha(codigo) {
    switch (codigo) {
      case 'senha_incorreta':
        return t('cred_senha_incorreta');
      case 'arquivo_ilegivel':
        return t('cred_senha_arquivo_ilegivel');
      case 'nao_se_aplica':
        return t('cred_senha_nao_se_aplica');
      case 'diretorio_invalido':
        return t('cred_senha_diretorio_invalido');
      case 'senha_invalida':
        return t('cred_senha_invalida');
      default:
        return null;
    }
  }

  async function desbloquearCredenciais() {
    const botao = $('btn-credenciais-desbloquear');
    const campo = $('credenciais-senha');
    const senha = campo.value;
    mostrar($('credenciais-alternativa-erro'), false);
    texto($('credenciais-alternativa-erro'), '');
    if (!senha) {
      // Sem senha não há chamada: nada é enviado nem gravado.
      mostrar($('credenciais-alternativa-erro'), true);
      texto($('credenciais-alternativa-erro'), t('cred_senha_vazia'));
      return;
    }
    botao.disabled = true;
    campo.disabled = true;
    try {
      const invoke = ponte();
      const vista = await invoke('setup_credenciais_desbloquear', { senha });
      ultimaCredencial = vista || {};
      pintarCredenciais(ultimaCredencial);
      // A migração do legado só é possível com o cofre aberto: a passada que
      // falhou no início roda agora, sem pedir clique extra.
      migrarLegado();
    } catch (erro) {
      const codigo = typeof erro === 'string' ? erro : '';
      const rotulo = rotuloFalhaSenha(codigo);
      mostrar($('credenciais-alternativa-erro'), true);
      texto(
        $('credenciais-alternativa-erro'),
        rotulo || t('erro_credenciais_desbloqueio', { msg: mensagem(erro) }),
      );
    } finally {
      // Transitória de verdade: a senha sai do campo em todo caminho, inclusive
      // sucesso e exceção. Reabrir a tela nunca mostra a senha anterior.
      campo.value = '';
      campo.disabled = false;
      botao.disabled = false;
    }
  }

  async function restaurarCredenciais() {
    const botao = $('btn-credenciais-restaurar');
    mostrar($('credenciais-erro'), false);
    texto($('credenciais-erro'), '');
    botao.disabled = true;
    try {
      const invoke = ponte();
      const vista = await invoke('setup_credenciais_restaurar');
      ultimaCredencial = vista || {};
      pintarCredenciais(ultimaCredencial);
    } catch (erro) {
      // O core recusa sem prometer estado: manter a vista atual e o botão na
      // tela deixa a nova tentativa (ou o desbloqueio) ao alcance do usuário.
      texto($('credenciais-erro'), t('erro_credenciais_restauracao', { msg: mensagem(erro) }));
      mostrar($('credenciais-erro'), true);
    } finally {
      botao.disabled = false;
    }
  }

  // Pede ao SO o desbloqueio do chaveiro (#2087, S04-y). A tela não recebe
  // segredo: o comando devolve `{resultado, vista}` e a repintura usa a vista
  // relida do estado vivo. "Não concluído" é dito na tela — um diálogo
  // cancelado pelo próprio SO não pode parecer falha de senha nem sucesso.
  async function desbloquearNoSistema() {
    const botao = $('btn-credenciais-desbloquear-so');
    mostrar($('credenciais-erro'), false);
    texto($('credenciais-erro'), '');
    texto($('credenciais-so-status'), '');
    mostrar($('credenciais-so-status'), false);
    botao.disabled = true;
    try {
      const invoke = ponte();
      const resposta = (await invoke('setup_credenciais_desbloquear_so')) || {};
      ultimaCredencial = resposta.vista || {};
      pintarCredenciais(ultimaCredencial);
      if (resposta.resultado === 'nao_concluido') {
        mostrar($('credenciais-so-status'), true);
        texto($('credenciais-so-status'), t('cred_desbloqueio_so_nao_concluido'));
      } else if (resposta.resultado === 'desbloqueado') {
        // Cofre aberto: a migração do legado pode rodar agora, sem clique.
        migrarLegado();
      }
    } catch (erro) {
      mostrar($('credenciais-erro'), true);
      texto($('credenciais-erro'), t('erro_credenciais_desbloqueio', { msg: mensagem(erro) }));
    } finally {
      botao.disabled = false;
    }
  }

  async function lerCredenciais() {
    const botao = $('btn-credenciais-atualizar');
    mostrar($('credenciais-erro'), false);
    texto($('credenciais-erro'), '');
    botao.disabled = true;
    try {
      const invoke = ponte();
      const vista = await invoke('setup_credenciais_estado');
      ultimaCredencial = vista || {};
      pintarCredenciais(ultimaCredencial);
    } catch (erro) {
      texto($('credenciais-erro'), t('erro_credenciais', { msg: mensagem(erro) }));
      mostrar($('credenciais-erro'), true);
    } finally {
      botao.disabled = false;
    }
  }

  // Onde o Garra Cloud responde. O core só confere que a base é segura
  // (https, host, sem userinfo/consulta/fragmento — `url_insegura`); ele NÃO
  // restringe o host, então este valor é a única escolha do destino.
  const NUVEM_BASE = 'https://garra.cloud';

  // 16 ou 32 bytes em hexadecimal: só [0-9a-f], alfabeto aceito pelo PKCE
  // (state 32 chars; verifier 64, dentro do mínimo RFC 7636). A entropia é do
  // `crypto.getRandomValues` do WebView; o desafio S256 é derivado no core.
  function hexAleatorio(bytes) {
    const b = new Uint8Array(bytes);
    crypto.getRandomValues(b);
    return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
  }

  // `setup_nuvem_login` só responde quando o navegador volta. Se ele nem abriu,
  // o link para abrir à mão está no estado da sessão, com a porta de retorno
  // ainda aberta. A falha de abertura é imediata, então bastam poucas leituras:
  // cada uma consulta o cofre do sistema, e a espera pode durar minutos.
  const ESPERAS_LINK_MS = [1000, 1000, 2000];

  async function mostrarLinkEnquantoEspera(emEspera) {
    for (const espera of ESPERAS_LINK_MS) {
      await new Promise((r) => setTimeout(r, espera));
      if (!emEspera()) return;
      let vista;
      try {
        vista = await ponte()('setup_nuvem_estado');
      } catch (_) {
        continue; // o erro que importa ao usuario e o do proprio login
      }
      if (emEspera() && vista && vista.acao === 'abrir_link') {
        ultimaNuvem = vista;
        pintarNuvem(ultimaNuvem);
        // Quem nao consegue abrir o link pode trocar este login por outro.
        $('btn-nuvem-conectar').disabled = false;
        return;
      }
    }
  }

  // Login mais recente pedido pela tela: a resposta de um anterior (trocado por
  // outro clique) nao pode desenhar por cima dele. O core ja a descarta.
  let loginNuvem = 0;

  // Abre o login do Garra Cloud no navegador do sistema (#2090, S07). O core
  // reserva a espera fora da trava, abre a porta de retorno e só devolve
  // `aguardando_conta` depois do retorno aceito — nunca "conectado" aqui.
  async function conectarNuvem() {
    const botao = $('btn-nuvem-conectar');
    mostrar($('nuvem-erro'), false);
    texto($('nuvem-erro'), '');
    botao.disabled = true;
    const este = ++loginNuvem;
    let esperando = true;
    try {
      const invoke = ponte();
      const login = invoke('setup_nuvem_login', {
        base: NUVEM_BASE,
        state: hexAleatorio(16),
        verifier: hexAleatorio(32),
      });
      mostrarLinkEnquantoEspera(() => esperando && este === loginNuvem);
      const vista = await login;
      esperando = false;
      if (este !== loginNuvem) return;
      ultimaNuvem = vista || {};
      pintarNuvem(ultimaNuvem);
    } catch (erro) {
      esperando = false;
      if (este !== loginNuvem) return;
      // `setup_nuvem_login` é `Result<Vista, Vista>`: a recusa do core chega
      // como a Vista serializada (com `codigo`/`mensagem`/`acao`), não como
      // `Error`. Ela é o estado que o core conhece — desenhá-la mantém a
      // mensagem e a ação dele. Só falha de ponte cai no texto genérico.
      const recusa = erro && typeof erro === 'object' && typeof erro.codigo === 'string';
      if (recusa) {
        ultimaNuvem = erro;
        pintarNuvem(ultimaNuvem);
      }
      const msg = recusa ? erro.mensagem || erro.codigo : mensagem(erro);
      texto($('nuvem-erro'), t('erro_nuvem_conectar', { msg }));
      mostrar($('nuvem-erro'), true);
    } finally {
      if (este === loginNuvem) botao.disabled = false;
    }
  }

  // Confirma a troca para outra instância da mesma conta (#2090, S109). O core
  // guardou a autorização que recusou; este gesto confirma exatamente o que a
  // tela já mostrou — não reenvia conta/instância, e sem recusa pendente o
  // próprio core devolve a vista atual como recusa.
  async function confirmarTrocaDeInstancia() {
    const botao = $('btn-nuvem-confirmar-instancia');
    mostrar($('nuvem-erro'), false);
    texto($('nuvem-erro'), '');
    botao.disabled = true;
    try {
      const invoke = ponte();
      const vista = await invoke('setup_nuvem_confirmar');
      ultimaNuvem = vista || {};
      pintarNuvem(ultimaNuvem);
    } catch (erro) {
      const recusa = erro && typeof erro === 'object' && typeof erro.codigo === 'string';
      if (recusa) {
        ultimaNuvem = erro;
        pintarNuvem(ultimaNuvem);
      }
      const msg = recusa ? erro.mensagem || erro.codigo : mensagem(erro);
      texto($('nuvem-erro'), t('erro_nuvem_confirmar', { msg }));
      mostrar($('nuvem-erro'), true);
    } finally {
      botao.disabled = false;
    }
  }

  // ---- Canais (#2091, S08) -----------------------------------------------
  // A tela nao decide canal nem estado: pede o picker ao core
  // (`setup_canais_opcoes`) e manda a selecao de volta
  // (`setup_canais_resumo`). Regras travadas pelos testes:
  //   1. o chat do app aparece marcado e nao pode ser desmarcado — ele nunca
  //      depende de token nem de pareamento;
  //   2. canal escolhido aparece como "Pendente", NUNCA como "Conversa
  //      aprovada": escolher nao e conectar, e conectar nao e aprovar;
  //   3. falha do comando vira mensagem acionavel e o botao volta a funcionar.

  function rotuloCanal(id) {
    switch (id) {
      case 'chat_local':
        return t('canal_chat_local');
      case 'telegram':
        return t('canal_telegram');
      case 'whatsapp':
        return t('canal_whatsapp');
      default:
        return String(id);
    }
  }

  function detalheCanal(id) {
    switch (id) {
      case 'chat_local':
        return t('canal_det_chat');
      case 'telegram':
        return t('canal_det_telegram');
      case 'whatsapp':
        return t('canal_det_whatsapp');
      default:
        return '';
    }
  }

  function rotuloEstadoCanal(estado) {
    switch (estado) {
      case 'nao_configurado':
        return t('est_nao_config');
      case 'pendente':
        return t('est_pendente');
      case 'conectado':
        return t('est_conectado');
      case 'conversa_aprovada':
        return t('est_aprovada');
      default:
        return String(estado);
    }
  }

  let ultimoPicker = null;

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
      detalhe.textContent = detalheCanal(opcao.id);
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

  let ultimoResumo = null;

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
      estado.textContent = rotuloEstadoCanal(linha.estado);
      li.append(nome, estado);
      lista.appendChild(li);
    }
    let mensagemFinal;
    if (resumo && resumo.so_chat_local) {
      mensagemFinal = t('resumo_so_chat');
    } else if (resumo && resumo.tem_pendencia) {
      mensagemFinal = t('resumo_pendencia');
    } else {
      mensagemFinal = t('resumo_nenhum');
    }
    texto($('canais-pendencia'), mensagemFinal);
    mostrar($('canais-resumo'), true);
  }

  async function carregarCanais() {
    const status = $('canais-status');
    mostrar(status, true);
    try {
      const invoke = ponte();
      const picker = await invoke('setup_canais_opcoes');
      ultimoPicker = picker || {};
      renderizarOpcoes(ultimoPicker);
    } catch (erro) {
      texto($('canais-erro'), t('erro_canais_listar', { msg: mensagem(erro) }));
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
      const invoke = ponte();
      const resumo = await invoke('setup_canais_resumo', {
        escolhidos: selecionados(),
      });
      ultimoResumo = resumo || {};
      pintarResumo(ultimoResumo);
    } catch (erro) {
      texto($('canais-erro'), t('erro_canais_resumo', { msg: mensagem(erro) }));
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

  // Ultimo resultado exibido, para repintar no idioma novo sem refazer a
  // consulta. Nunca guarda o token: so o @usuario confirmado ou a mensagem.
  let ultimoBotTelegram = null;
  let ultimoErroTelegram = null;

  function pintarBotTelegram(bot) {
    texto(
      $('canais-telegram-bot'),
      bot.usuario
        ? t('telegram_bot_confirmado_usuario', { usuario: bot.usuario })
        : t('telegram_bot_confirmado'),
    );
  }

  function pintarErroTelegram(erro) {
    texto(
      $('canais-telegram-erro'),
      erro.vazio ? t('erro_telegram_vazio') : t('erro_telegram', { msg: erro.msg }),
    );
  }

  // ---- Associação persistida do Telegram (#2091, S28) --------------------
  // A tela nao decide se ha dono: `setup_canais_associacao_estado` le o
  // documento com esquema fechado no core. `associado` mostra o bot; qualquer
  // duvida chega como `recomecar` e a tela pede o pareamento de novo — documento
  // ilegivel nunca herda acesso. Leitura que falha nao afirma nada.

  let ultimaAssociacao = null;

  function pintarAssociacaoTelegram(estado) {
    const alvo = $('canais-telegram-associacao');
    if (!estado || !estado.estado || estado.estado === 'primeiro_pareamento') {
      mostrar(alvo, false);
      texto(alvo, '');
      return;
    }
    if (estado.estado === 'associado') {
      texto(alvo, t('telegram_associacao_ativa', { usuario: stateUsuario(estado) }));
    } else {
      texto(alvo, t('telegram_associacao_recomecar'));
    }
    mostrar(alvo, true);
  }

  function stateUsuario(estado) {
    return estado && estado.bot_usuario ? String(estado.bot_usuario) : '';
  }

  async function lerAssociacaoDoTelegram() {
    try {
      const estado = await window.__TAURI__.core.invoke('setup_canais_associacao_estado');
      ultimaAssociacao = estado && estado.estado ? estado : null;
      pintarAssociacaoTelegram(ultimaAssociacao);
    } catch (_) {
      // Nao conseguiu ler: nao afirma associacao nem recomeco.
      ultimaAssociacao = null;
      mostrar($('canais-telegram-associacao'), false);
    }
  }

  async function verificarBotDoTelegram() {
    const botao = $('btn-canais-telegram-verificar');
    const campo = $('canais-telegram-token');
    const token = String(campo.value || '').trim();
    mostrar($('canais-telegram-erro'), false);
    texto($('canais-telegram-erro'), '');
    mostrar($('canais-telegram-resultado'), false);
    ultimoBotTelegram = null;
    ultimoErroTelegram = null;
    if (!token) {
      ultimoErroTelegram = { vazio: true };
      texto($('canais-telegram-erro'), t('erro_telegram_vazio'));
      mostrar($('canais-telegram-erro'), true);
      return;
    }
    botao.disabled = true;
    try {
      if (!window.__TAURI__ || !window.__TAURI__.core || !window.__TAURI__.core.invoke) {
        throw new Error(t('erro_sem_ponte'));
      }
      const bot = await window.__TAURI__.core.invoke('setup_canais_verificar_telegram', {
        token: token,
      });
      ultimoBotTelegram = { usuario: bot && bot.usuario ? String(bot.usuario) : '' };
      pintarBotTelegram(ultimoBotTelegram);
      mostrar($('canais-telegram-resultado'), true);
    } catch (erro) {
      ultimoErroTelegram = { msg: erro && erro.message ? erro.message : String(erro) };
      pintarErroTelegram(ultimoErroTelegram);
      mostrar($('canais-telegram-erro'), true);
      // Token recusado pelo Telegram sai do campo agora: a proxima tentativa
      // parte de um valor novo, e um segredo que o servico recusou nao fica
      // parado na tela. Na verificacao aceita o campo permanece, porque o
      // pareamento logo abaixo le o mesmo token.
      campo.value = '';
    } finally {
      botao.disabled = false;
    }
  }

  // ---- Pareamento do Telegram (#2087, S04-v) ------------------------------
  // A tela conduz a sessao que a casca abriu. Regras travadas pelos testes:
  //   1. link, prazo e tentativas vem do core; o token nunca volta para o texto;
  //   2. o pulso e ritmo da tela e PARA quando o contrato diz `terminada`;
  //   3. "associado" so quando a persistencia nao falhou; gravacao que falhou e
  //      erro acionavel (o codigo `falhou` e a unica fonte desse veredito);
  //   4. falha de leitura tem mensagem por codigo e NAO encerra o intervalo: o
  //      cursor nao andou, entao a proxima passada ainda pode associar.
  const INTERVALO_PULSO_MS = 3000;
  let timerPareamento = null;
  let ultimoGuiaPareamento = null;
  // `{ persistencia, falha_de_leitura }` do ultimo pulso. Repintado no idioma
  // novo sem repetir a consulta; nunca guarda token nem codigo.
  let ultimoPulsoPareamento = null;
  // Geracao do pareamento: um pulso que ainda estava em voo quando o usuario
  // pediu um codigo novo nao pode repintar o link do codigo antigo.
  let geracaoPareamento = 0;

  function pararPulso() {
    if (timerPareamento !== null) {
      clearInterval(timerPareamento);
      timerPareamento = null;
    }
  }

  function iniciarPulso() {
    pararPulso();
    timerPareamento = setInterval(function () {
      pulsarPareamento();
    }, INTERVALO_PULSO_MS);
  }

  function minutosDe(guia) {
    if (!guia || !guia.expira_em) return null;
    const falta = Number(guia.expira_em) - Math.floor(Date.now() / 1000);
    if (!Number.isFinite(falta)) return null;
    return falta > 0 ? Math.ceil(falta / 60) : 0;
  }

  function motivoDoGuia(codigo) {
    return t('telegram_motivo_' + String(codigo || 'expirado'));
  }

  function mensagemDoPulso() {
    const pulso = ultimoPulsoPareamento;
    if (!pulso) return null;
    if (pulso.persistencia === 'falhou') return t('telegram_persistencia_falhou');
    if (pulso.falha_de_leitura) {
      return t('telegram_falha_leitura_' + String(pulso.falha_de_leitura));
    }
    return null;
  }

  function pintarPareamento() {
    const alvo = $('canais-telegram-pareamento');
    const cancelar = $('btn-canais-telegram-cancelar');
    const guia = ultimoGuiaPareamento;
    if (!guia) {
      mostrar(alvo, false);
      mostrar(cancelar, false);
      return;
    }
    mostrar(alvo, true);
    // Cancelar so existe enquanto ha espera: codigo morto ou dono ja
    // associado nao tem o que cancelar.
    mostrar(cancelar, guia.estado === 'aguardando');
    const link = $('canais-telegram-link');
    const prazo = $('canais-telegram-prazo');
    const estado = $('canais-telegram-pareamento-estado');
    const erro = $('canais-telegram-pareamento-erro');
    if (guia.link) {
      link.href = String(guia.link);
      texto(link, t('telegram_pareamento_abrir'));
      mostrar(link, true);
    } else {
      link.removeAttribute('href');
      texto(link, '');
      mostrar(link, false);
    }
    const minutos = minutosDe(guia);
    if (guia.estado === 'aguardando' && minutos !== null) {
      texto(
        prazo,
        t('telegram_pareamento_prazo', {
          minutos: minutos,
          tentativas: Number(guia.tentativas_restantes || 0),
        }),
      );
      mostrar(prazo, true);
    } else {
      texto(prazo, '');
      mostrar(prazo, false);
    }
    const persistencia = ultimoPulsoPareamento && ultimoPulsoPareamento.persistencia;
    if (guia.estado === 'aguardando') {
      texto(estado, t('telegram_pareamento_aguardando'));
    } else if (guia.estado === 'associado' && persistencia !== 'falhou') {
      texto(estado, t('telegram_pareamento_associado'));
    } else if (guia.estado === 'associado') {
      texto(estado, t('telegram_pareamento_associado_nao_gravado'));
    } else {
      texto(estado, t('telegram_pareamento_encerrado', { motivo: motivoDoGuia(guia.motivo) }));
    }
    const aviso = mensagemDoPulso();
    texto(erro, aviso || '');
    mostrar(erro, Boolean(aviso));
  }

  async function parearBotDoTelegram() {
    const botao = $('btn-canais-telegram-parear');
    const campo = $('canais-telegram-token');
    const token = String(campo.value || '').trim();
    mostrar($('canais-telegram-erro'), false);
    texto($('canais-telegram-erro'), '');
    pararPulso();
    geracaoPareamento += 1;
    ultimoGuiaPareamento = null;
    ultimoPulsoPareamento = null;
    mostrar($('canais-telegram-pareamento'), false);
    if (!token) {
      texto($('canais-telegram-erro'), t('erro_telegram_vazio'));
      mostrar($('canais-telegram-erro'), true);
      return;
    }
    botao.disabled = true;
    try {
      const invoke = ponte();
      const guia = await invoke('setup_canais_telegram_parear', { token: token });
      ultimoGuiaPareamento = guia || null;
      pintarPareamento();
      if (guia && guia.estado === 'aguardando') {
        iniciarPulso();
      } else if (guia && guia.estado === 'associado') {
        lerAssociacaoDoTelegram();
      }
    } catch (erro) {
      texto($('canais-telegram-erro'), t('erro_telegram_pareamento', { msg: mensagem(erro) }));
      mostrar($('canais-telegram-erro'), true);
    } finally {
      // O token cumpriu seu papel em qualquer desfecho — espera aberta,
      // recusa do Telegram ou excecao: sai do campo em todo caminho de saida,
      // como a senha do cofre. A proxima tentativa parte de um valor novo.
      campo.value = '';
      botao.disabled = false;
    }
  }

  async function pulsarPareamento() {
    const geracao = geracaoPareamento;
    try {
      const invoke = ponte();
      const pulso = await invoke('setup_canais_telegram_pulsar');
      if (geracao !== geracaoPareamento) return;
      if (pulso && pulso.guia) ultimoGuiaPareamento = pulso.guia;
      ultimoPulsoPareamento = pulso
        ? { persistencia: pulso.persistencia, falha_de_leitura: pulso.falha_de_leitura }
        : null;
      if (pulso && pulso.terminada) pararPulso();
      pintarPareamento();
      if (
        pulso &&
        pulso.guia &&
        pulso.guia.estado === 'associado' &&
        pulso.persistencia !== 'falhou'
      ) {
        lerAssociacaoDoTelegram();
      }
    } catch (erro) {
      if (geracao !== geracaoPareamento) return;
      // Erro do comando (sem sessao, interrompido) nao e falha de leitura:
      // insistir no intervalo so repetiria a mesma recusa.
      pararPulso();
      texto($('canais-telegram-erro'), t('erro_telegram_pulso', { msg: mensagem(erro) }));
      mostrar($('canais-telegram-erro'), true);
    }
  }

  async function cancelarPareamento() {
    const botao = $('btn-canais-telegram-cancelar');
    botao.disabled = true;
    // A espera acabou por decisao da pessoa: o intervalo para antes da
    // resposta, e a geracao invalida qualquer pulso ainda em voo.
    pararPulso();
    geracaoPareamento += 1;
    try {
      const invoke = ponte();
      const guia = await invoke('setup_canais_telegram_cancelar');
      $('canais-telegram-token').value = '';
      ultimoGuiaPareamento = guia || null;
      ultimoPulsoPareamento = null;
      pintarPareamento();
    } catch (erro) {
      texto($('canais-telegram-erro'), t('erro_telegram_cancelar', { msg: mensagem(erro) }));
      mostrar($('canais-telegram-erro'), true);
    } finally {
      botao.disabled = false;
    }
  }

  // ── Teste de conversa (#2092, S09) ─────────────────────────────────────
  //
  // Regras da tela:
  //   1. o identificador vem do core (`setup_conversa_convidar`) e aparece UMA
  //      vez — a mensagem que a pessoa envia e exatamente esse id;
  //   2. validar so habilita depois de um convite emitido neste processo:
  //      sem convite nao existe teste que possa fechar;
  //   3. nem o canal nem o desfecho vem da tela: `setup_conversa_validar` le
  //      o vinculo e a evidencia do disco; aqui so se mostra o resultado, e
  //      um checkpoint sem a etapa validada NAO passa por aprovacao.
  let ultimoConvite = null;
  let ultimoResultadoConversa = null;
  let ultimoErroTeste = null;
  let testeEmAndamento = false;

  function habilitarTeste() {
    $('btn-teste-convidar').disabled = testeEmAndamento;
    $('btn-teste-validar').disabled = testeEmAndamento || !ultimoConvite;
  }

  function pintarConvite(convite) {
    texto($('teste-mensagem'), convite.id);
    mostrar($('teste-convite'), true);
  }

  function etapaDoTesteValidada(checkpoint) {
    return Boolean(
      checkpoint && checkpoint.etapas &&
        checkpoint.etapas.teste_conversa === 'validado',
    );
  }

  function pintarResultadoConversa(resultado) {
    texto($('teste-canal'), rotuloCanal(resultado.canal));
    texto($('teste-etapa'), t('teste_ok'));
    mostrar($('teste-resultado'), true);
  }

  function erroDoTeste(chave, erro) {
    ultimoErroTeste = mensagem(erro);
    texto($('teste-erro'), t(chave, { msg: ultimoErroTeste }));
    mostrar($('teste-erro'), true);
  }

  async function convidarParaTeste() {
    mostrar($('teste-erro'), false);
    mostrar($('teste-resultado'), false);
    ultimoErroTeste = null;
    ultimoResultadoConversa = null;
    testeEmAndamento = true;
    habilitarTeste();
    try {
      const invoke = ponte();
      const convite = await invoke('setup_conversa_convidar');
      ultimoConvite = convite;
      pintarConvite(convite);
    } catch (erro) {
      ultimoConvite = null;
      mostrar($('teste-convite'), false);
      erroDoTeste('teste_erro_convidar', erro);
    } finally {
      testeEmAndamento = false;
      habilitarTeste();
    }
  }

  async function validarConversa() {
    if (!ultimoConvite) return;
    mostrar($('teste-erro'), false);
    ultimoErroTeste = null;
    testeEmAndamento = true;
    habilitarTeste();
    mostrar($('teste-status'), true);
    try {
      const invoke = ponte();
      const resultado = await invoke('setup_conversa_validar');
      if (!etapaDoTesteValidada(resultado && resultado.checkpoint)) {
        // A casca respondeu, mas o checkpoint nao declara a etapa validada:
        // isso nao e aprovacao e nao pode aparecer como tal.
        ultimoErroTeste = t('teste_etapa_ausente');
        texto($('teste-erro'), ultimoErroTeste);
        mostrar($('teste-erro'), true);
      } else {
        ultimoResultadoConversa = resultado;
        pintarResultadoConversa(resultado);
      }
    } catch (erro) {
      erroDoTeste('teste_erro_validar', erro);
    } finally {
      mostrar($('teste-status'), false);
      testeEmAndamento = false;
      habilitarTeste();
    }
  }

  // ---- Atualização (#2085, S02) ------------------------------------------
  // A tela não decide se a atualização é possível nem o que herdar: chama
  // `setup_atualizacao_preparar` (que lê escolhas/checkpoint e grava o novo
  // checkpoint) e exibe `herdadas`, `divergencias` e o resumo. Segunda chamada
  // é idempotente (herdadas vazias), então "nada herdado" não é erro.

  function rotuloEtapa(etapa) {
    switch (etapa) {
      case 'idioma':
        return t('etapa_idioma');
      case 'destino':
        return t('etapa_destino');
      case 'preparacao':
        return t('etapa_preparacao');
      case 'inteligencia':
        return t('etapa_inteligencia');
      case 'identidade':
        return t('etapa_identidade');
      case 'canal':
        return t('etapa_canal');
      case 'teste_conversa':
        return t('etapa_teste');
      default:
        return String(etapa);
    }
  }

  // ---- Retomada da instalação interrompida (#2084, S01) -------------------
  // O core persiste `setup-checkpoint.json`; sem lê-lo ao abrir, fechar o
  // Setup no meio da jornada perde o que já foi validado e a pessoa recomeça
  // do zero. A tela só lê: quem grava é a casca, jamais a webview.

  let ultimoCheckpoint = null;

  function rotuloEstadoEtapa(estado) {
    switch (estado) {
      case 'validado':
        return t('retomada_estado_validado');
      case 'aguardando_acao':
        return t('retomada_estado_aguardando_acao');
      case 'em_andamento':
        return t('retomada_estado_em_andamento');
      case 'falhou':
        return t('retomada_estado_falhou');
      case 'cancelado':
        return t('retomada_estado_cancelado');
      default:
        return estado ? String(estado) : '';
    }
  }

  const ETAPAS_DA_RETOMADA = [
    'idioma',
    'destino',
    'preparacao',
    'inteligencia',
    'identidade',
    'canal',
    'teste_conversa',
  ];

  function pintarRetomada(checkpoint) {
    const painel = $('retomada');
    if (!painel) return;
    const etapas = checkpoint && checkpoint.etapas ? checkpoint.etapas : null;
    // Instalação concluída não tem o que retomar; checkpoint ilegível também
    // não pode virar um painel com estado inventado.
    if (!etapas || checkpoint.concluido === true) {
      mostrar(painel, false);
      return;
    }
    const lista = $('retomada-etapas');
    lista.replaceChildren();
    let proximo = null;
    for (const etapa of ETAPAS_DA_RETOMADA) {
      const estado = etapas[etapa];
      if (estado && estado !== 'nao_iniciado' && estado !== 'nao_selecionado') {
        const li = document.createElement('li');
        li.setAttribute('data-testid', 'retomada-etapa-' + etapa);
        li.setAttribute('data-etapa', etapa);
        li.textContent = rotuloEtapa(etapa) + ' — ' + rotuloEstadoEtapa(estado);
        lista.appendChild(li);
      }
      if (proximo === null && estado && estado !== 'validado' && estado !== 'nao_selecionado') {
        proximo = etapa;
      }
    }
    if (lista.children.length === 0) {
      mostrar(painel, false);
      return;
    }
    // Sem etapa pendente listada, o próximo passo é a que ainda não começou.
    if (proximo === null) {
      proximo = ETAPAS_DA_RETOMADA.find((e) => etapas[e] !== 'validado') || null;
    }
    if (proximo) {
      texto($('retomada-proximo'), t('retomada_retomar_de', { etapa: rotuloEtapa(proximo) }));
      mostrar($('retomada-proximo'), true);
    } else {
      texto($('retomada-proximo'), '');
      mostrar($('retomada-proximo'), false);
    }
    mostrar(painel, true);
  }

  async function lerCheckpoint() {
    try {
      const invoke = ponte();
      ultimoCheckpoint = await invoke('setup_checkpoint_ler');
    } catch (_) {
      // Checkpoint ilegível ou casca ausente não pode travar a tela.
      ultimoCheckpoint = null;
    }
    pintarRetomada(ultimoCheckpoint);
  }

  function textoDivergencia(d) {
    const tipo = d && d.tipo;
    if (tipo === 'versao_diferente') {
      return t('div_versao', {
        registrada: d.registrada || t('valor_desconhecido'),
        encontrada: d.encontrada || t('valor_desconhecido'),
      });
    }
    if (tipo === 'destino_ausente') {
      return t('div_destino');
    }
    if (tipo === 'config_ausente') {
      return t('div_config');
    }
    if (tipo === 'processo_em_execucao') {
      return t('div_processo');
    }
    if (tipo === 'credencial_perdida') {
      return t('div_credencial_perdida', {
        estado: d.estado ? String(d.estado) : t('valor_desconhecido'),
      });
    }
    if (tipo === 'credencial_bloqueada') {
      return t('div_credencial_bloqueada');
    }
    if (tipo === 'cofre_ilegivel') {
      return t('div_cofre_ilegivel');
    }
    if (tipo === 'reinicio_do_sistema') {
      const modo =
        d.modo_inicio === 'servico_sistema' ? t('div_reinicio_servico') : '';
      return t('div_reinicio', { modo });
    }
    return t('div_outro', { tipo: String(tipo) });
  }

  let ultimoPreparo = null;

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
        ? t('preparo_resumo_ok', {
            itens: herdadas.map(rotuloEtapa).join(', ').toLowerCase(),
          })
        : t('preparo_resumo_nada'),
    );
    mostrar($('preparo'), true);
  }

  function limparPreparo() {
    mostrar($('preparo'), false);
    mostrar($('preparar-erro'), false);
    texto($('preparar-erro'), '');
  }

  // ---- Plano antes do download (#2085, S02) -------------------------------
  // A tela não calcula custo nenhum: exibe os passos, os totais e o veredito
  // de espaço que o core devolveu em `setup_plano_vista`. Quando não cabe, a
  // tela diz quanto falta em vez de só recusar; estimativa aparece como
  // estimativa, nunca como medida.

  let ultimoPlano = null;

  function rotuloPasso(etapa) {
    switch (etapa) {
      case 'remover_anterior':
        return t('passo_remover_anterior');
      case 'baixar':
        return t('passo_baixar');
      case 'verificar_artefato':
        return t('passo_verificar_artefato');
      case 'instalar_pacote_nativo':
        return t('passo_instalar_pacote_nativo');
      case 'substituir_binario':
        return t('passo_substituir_binario');
      case 'criar_atalho':
        return t('passo_criar_atalho');
      default:
        // Etapa nova do core aparece pelo nome estável, nunca some da lista.
        return String(etapa);
    }
  }

  function limparPlano() {
    mostrar($('plano'), false);
    mostrar($('plano-erro'), false);
    texto($('plano-erro'), '');
    mostrar($('plano-estimado'), false);
    mostrar($('card-plano-falta'), false);
  }

  function pintarPlano(resultado) {
    const vista = (resultado && resultado.vista) || {};
    const passos = Array.isArray(vista.passos) ? vista.passos : [];
    const lista = $('plano-passos');
    lista.textContent = '';
    for (const passo of passos) {
      const li = document.createElement('li');
      li.setAttribute('data-passo', passo.etapa);
      let rotulo = rotuloPasso(passo.etapa);
      if (passo.elevacao) rotulo += ' · ' + t('plano_passo_eleva');
      if (passo.destrutivo) rotulo += ' · ' + t('plano_passo_destrutivo');
      const custo = t('plano_passo_custo', {
        download: bytes(passo.download_bytes),
        disco: bytes(passo.disco_bytes),
      });
      li.textContent = rotulo + ' — ' + custo;
      lista.appendChild(li);
    }

    texto(
      $('plano-totais'),
      t('plano_totais_texto', {
        download: bytes(vista.download_total),
        disco: bytes(vista.disco_total),
        pico: bytes(vista.espaco_necessario),
      }),
    );
    mostrar($('plano-estimado'), Boolean(resultado && resultado.instalado_estimado));

    texto(
      $('plano-espaco'),
      vista.cabe
        ? t('plano_cabe', { disponivel: bytes(vista.espaco_disponivel) })
        : t('plano_nao_cabe', { disponivel: bytes(vista.espaco_disponivel) }),
    );
    $('card-plano-espaco').classList.toggle('estado-insuficiente', !vista.cabe);
    if (!vista.cabe) {
      texto($('plano-falta'), t('plano_falta_texto', { falta: bytes(vista.falta_bytes) }));
      mostrar($('card-plano-falta'), true);
    } else {
      mostrar($('card-plano-falta'), false);
    }
    mostrar($('plano'), true);
  }

  async function conferirPlano() {
    const botao = $('btn-plano');
    limparPlano();
    ultimoPlano = null;
    botao.disabled = true;
    mostrar($('plano-status'), true);
    try {
      const invoke = ponte();
      const resultado = await invoke('setup_plano_vista');
      ultimoPlano = resultado || {};
      pintarPlano(ultimoPlano);
    } catch (erro) {
      texto($('plano-erro'), t('erro_plano', { msg: mensagem(erro) }));
      mostrar($('plano-erro'), true);
    } finally {
      mostrar($('plano-status'), false);
      botao.disabled = false;
    }
  }

  // ---- Dependências do pacote nativo (#2094, S11) -------------------------
  // A tela não mede nem instala nada: chama `setup_pacotes_preparo` com o
  // formato que o asset resolvido declarou e desenha a `VistaDoPreparo` do
  // core. Três regras que os testes travam:
  //   1. `nao_medido` nunca vira lista de pacotes nem comando — ausência de
  //      medida não é evidência de ausência de biblioteca;
  //   2. formato que este preparo não mede (DMG, MSI, NSIS, binário por cópia)
  //      aparece como "não se aplica", nunca como `deb` por omissão;
  //   3. nada aqui executa o comando: ele é texto para a pessoa rodar no
  //      terminal, porque instalar pacote do sistema pede administrador.

  let ultimaVistaDeps = null;
  let depsNaoSeAplica = false;
  let ultimoErroDeps = null;

  function motivoDeps(codigo) {
    switch (codigo) {
      case 'gerenciador_nao_identificado':
        return t('deps_motivo_gerenciador_nao_identificado');
      case 'listagem_falhou':
        return t('deps_motivo_listagem_falhou');
      case 'listagem_vazia':
        return t('deps_motivo_listagem_vazia');
      default:
        // Motivo novo do core aparece pelo código estável, nunca em branco.
        return codigo ? t('deps_motivo_outro', { codigo: String(codigo) }) : '';
    }
  }

  function limparDeps() {
    ultimoErroDeps = null;
    mostrar($('deps'), false);
    mostrar($('deps-erro'), false);
    texto($('deps-erro'), '');
    mostrar($('deps-status'), false);
    mostrar($('card-deps-faltando'), false);
    mostrar($('card-deps-opcionais'), false);
    mostrar($('card-deps-comando'), false);
    mostrar($('card-deps-alternativa'), false);
    mostrar($('deps-motivo'), false);
    $('deps-faltando').replaceChildren();
    $('deps-opcionais').replaceChildren();
    $('card-deps-estado').classList.remove('estado-insuficiente');
  }

  function listaDeps(el, itens) {
    el.replaceChildren();
    for (const item of itens) {
      const li = document.createElement('li');
      li.textContent = String(item);
      el.appendChild(li);
    }
  }

  function pintarDeps(vista) {
    const estado = (vista && vista.estado) || 'nao_medido';
    const naoMedido = estado === 'nao_medido';
    // Defesa em profundidade: mesmo que uma casca antiga mande lista ou
    // comando junto de `nao_medido`, a tela não mostra — não medido não é
    // bloqueado.
    const faltando = naoMedido ? [] : (vista && vista.faltando) || [];
    const opcionais = naoMedido ? [] : (vista && vista.opcionais_faltando) || [];
    const comando = naoMedido ? null : vista && vista.comando;
    const alternativa = naoMedido ? null : vista && vista.alternativa;
    const motivo = vista && vista.motivo;

    const rotulo = {
      completo: t('deps_estado_completo'),
      bloqueado: t('deps_estado_bloqueado'),
      nao_medido: t('deps_estado_nao_medido'),
    }[estado];
    texto($('deps-estado'), rotulo || String(estado));
    $('card-deps-estado').classList.toggle('estado-insuficiente', estado === 'bloqueado');

    const temMotivo = naoMedido && Boolean(motivo);
    if (temMotivo) texto($('deps-motivo'), motivoDeps(motivo));
    mostrar($('deps-motivo'), temMotivo);

    listaDeps($('deps-faltando'), faltando);
    mostrar($('card-deps-faltando'), faltando.length > 0);

    listaDeps($('deps-opcionais'), opcionais);
    mostrar($('card-deps-opcionais'), opcionais.length > 0);

    if (comando) texto($('deps-comando'), comando);
    mostrar($('card-deps-comando'), Boolean(comando));

    if (alternativa) texto($('deps-alternativa'), alternativa);
    mostrar($('card-deps-alternativa'), Boolean(alternativa));

    let resumo;
    if (estado === 'completo') {
      resumo = opcionais.length > 0
        ? t('deps_resumo_completo_opcionais', { itens: opcionais.join(', ') })
        : t('deps_resumo_completo');
    } else if (estado === 'bloqueado') {
      resumo = t('deps_resumo_bloqueado', {
        itens: faltando.join(', '),
        quantos: faltando.length,
      });
    } else if (naoMedido) {
      resumo = t('deps_resumo_nao_medido');
    } else {
      resumo = t('deps_resumo_desconhecido', { estado: String(estado) });
    }
    texto($('deps-resumo'), resumo);
    mostrar($('deps'), true);
  }

  function pintarDepsNaoSeAplica() {
    texto($('deps-estado'), t('deps_estado_nao_se_aplica'));
    texto($('deps-resumo'), t('deps_nao_se_aplica'));
    mostrar($('deps'), true);
  }

  async function conferirDeps() {
    const botao = $('btn-deps');
    limparDeps();
    ultimaVistaDeps = null;
    depsNaoSeAplica = false;
    botao.disabled = true;
    mostrar($('deps-status'), true);
    try {
      const invoke = ponte();
      // O formato vem do asset que a release publica — a mesma fonte do plano.
      // Sem isso a tela não sabe se mede apt, dnf ou AppImage.
      let formato = ultimoPlano && ultimoPlano.formato_pacote;
      if (!formato) {
        const plano = await invoke('setup_plano_vista');
        ultimoPlano = plano || {};
        pintarPlano(ultimoPlano);
        formato = ultimoPlano.formato_pacote;
      }
      if (!formato) {
        depsNaoSeAplica = true;
        pintarDepsNaoSeAplica();
        return;
      }
      const vista = await invoke('setup_pacotes_preparo', { alvo: formato });
      ultimaVistaDeps = vista || {};
      pintarDeps(ultimaVistaDeps);
    } catch (erro) {
      ultimoErroDeps = mensagem(erro);
      texto($('deps-erro'), t('erro_deps', { msg: mensagem(erro) }));
      mostrar($('deps-erro'), true);
    } finally {
      mostrar($('deps-status'), false);
      botao.disabled = false;
    }
  }

  async function preparar() {
    const botao = $('btn-preparar');
    const status = $('preparar-status');
    limparPreparo();
    ultimoPreparo = null;
    botao.disabled = true;
    mostrar(status, true);
    try {
      const invoke = ponte();
      const resultado = await invoke('setup_atualizacao_preparar');
      ultimoPreparo = resultado || {};
      pintarPreparo(ultimoPreparo);
    } catch (erro) {
      texto($('preparar-erro'), t('erro_preparar', { msg: mensagem(erro) }));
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
  // Último pedido aceito: retomar repete o MESMO pedido (a tela não remonta
  // URL nem checksum). O byte de início é decidido pelo transporte.
  let ultimoPedido = null;

  function bytes(valor) {
    const n = Number(valor) || 0;
    if (n < 1000) return n + ' B';
    if (n < 1e6) return (n / 1e3).toFixed(1) + ' kB';
    if (n < 1e9) return (n / 1e6).toFixed(1) + ' MB';
    return (n / 1e9).toFixed(1) + ' GB';
  }

  function pintarProgresso(baixados, total) {
    const tam = Number(total) || 0;
    const b = Number(baixados) || 0;
    const pct = tam > 0 ? Math.min(100, Math.round((b * 100) / tam)) : 0;
    texto($('download-texto'), t('dl_progresso', { feito: bytes(b), total: bytes(tam), pct: pct }));
    $('download-barra').value = pct;
  }

  // A vista vem do Rust (`execucao_vista::vista`), derivada do `Download` real:
  // fase, percentual truncado, falta e os botões permitidos naquele estado. A
  // tela não recalcula nada — só desenha e liga o botão que a vista autoriza.
  function pintarExecucao(vista) {
    if (!vista || typeof vista !== 'object') return;
    const fase = String(vista.fase || '');
    const rotulo = fase ? t('exe_fase_' + fase) : '';
    texto($('download-fase'), rotulo);
    mostrar($('download-fase'), !!rotulo);

    const total = Number(vista.total) || 0;
    if (total > 0) {
      texto(
        $('download-falta'),
        vista.verificacao_pendente
          ? t('exe_verificando')
          : t('exe_falta', { falta: bytes(vista.falta_bytes) }),
      );
      mostrar($('download-falta'), true);
    } else {
      mostrar($('download-falta'), false);
    }
    $('download-barra').value = Number(vista.percentual) || 0;

    const cancelar = $('btn-download-cancelar');
    if (vista.pode_cancelar) {
      mostrar(cancelar, true);
    } else {
      mostrar(cancelar, false);
      cancelar.disabled = false;
    }
    const retomar = $('btn-download-retomar');
    if (vista.pode_retomar) {
      retomar.disabled = false;
      mostrar(retomar, true);
    } else {
      mostrar(retomar, false);
    }
  }

  async function retomarDownload() {
    if (!ultimoPedido) return;
    const botao = $('btn-download-retomar');
    botao.disabled = true;
    await iniciarDownload(ultimoPedido);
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
    texto($('download-status'), t('dl_cancelando'));
    mostrar($('download-status'), true);
    try {
      if (!window.__TAURI__ || !window.__TAURI__.core || !window.__TAURI__.core.invoke) {
        throw new Error('interface sem a ponte do aplicativo');
      }
      await window.__TAURI__.core.invoke('setup_download_cancelar');
    } catch (erro) {
      mostrarErroDownload(
        t('erro_cancelar_download', {
          msg: erro && erro.message ? erro.message : erro,
        }),
        t('dl_acao_reabrir'),
      );
    }
  }

  async function iniciarDownload(pedido) {
    const botao = $('btn-download-cancelar');
    baixando = true;
    ultimoPedido = pedido || null;
    mostrar($('download'), true);
    mostrar($('download-erro'), false);
    texto($('download-erro'), '');
    mostrar(botao, true);
    botao.disabled = false;
    mostrar($('btn-download-retomar'), false);
    mostrar($('download-fase'), false);
    mostrar($('download-falta'), false);
    pintarProgresso(0, (pedido && pedido.total) || 0);
    texto($('download-status'), t('dl_status'));
    mostrar($('download-status'), true);
    try {
      if (!window.__TAURI__ || !window.__TAURI__.core || !window.__TAURI__.core.invoke) {
        throw new Error('interface sem a ponte do aplicativo');
      }
      const vista = await window.__TAURI__.core.invoke('setup_download_iniciar', pedido || {});
      baixando = false;
      mostrar(botao, false);
      pintarProgresso(vista && vista.bytes, vista && vista.total);
      const partes = [t(vista && vista.verificado ? 'dl_ok_verificado' : 'dl_ok_concluido')];
      if (vista && vista.retomou) partes.push(t('dl_retomado'));
      texto($('download-status'), partes.join(' · '));
      if (vista && vista.verificado && pedido && pedido.destino) {
        liberarInstalacao(pedido);
      }
    } catch (erro) {
      baixando = false;
      const vista = erro && typeof erro === 'object' ? erro : {};
      mostrarErroDownload(
        t('erro_download', {
          msg: vista.mensagem || (erro && erro.message) || String(erro),
        }),
        vista.acao,
        vista.bytes,
        vista.total,
      );
      texto($('download-status'), t('dl_interrompido'));
      botao.disabled = false;
    }
  }

  window.setupDownloadIniciar = iniciarDownload;

  // ---- Diretórios por origem (#2085, S02) --------------------------------
  // A vista (`setup_diretorios_vista`) é do core: ela diz, papel por papel,
  // quem decide o caminho. A tela só desenha campo onde `escolhivel` é true e
  // manda o documento inteiro de volta em `setup_escolhas_gravar` — a validação
  // (vazio, relativo, iguais, sobreposto) continua sendo do core e reaparece
  // na vista seguinte como `corrigir_diretorios`.

  let ultimaVistaDirs = null;

  function rotuloMotivoDirs(motivo) {
    switch (motivo) {
      case 'vazio':
        return t('dirs_motivo_vazio');
      case 'relativo':
        return t('dirs_motivo_relativo');
      case 'nao_normalizado':
        return t('dirs_motivo_nao_normalizado');
      case 'iguais':
        return t('dirs_motivo_iguais');
      case 'sobreposto':
        return t('dirs_motivo_sobreposto');
      default:
        return t('dirs_motivo_desconhecido');
    }
  }

  function rotuloFixacaoDirs(papel) {
    if (papel && papel.escolhivel === true) return t('dirs_fixacao_livre');
    const f = papel && papel.fixacao;
    if (f === 'indefinida') return t('dirs_fixacao_indefinida');
    if (f && typeof f === 'object' && f.gerenciador) {
      return t('dirs_fixacao_gerenciador', { gerenciador: String(f.gerenciador) });
    }
    return t('dirs_fixacao_desconhecida');
  }

  function pintarDiretorios(vista) {
    const v = vista || {};
    const codigo = v.codigo || 'definir_diretorios';
    const papeis = Array.isArray(v.papeis) ? v.papeis : [];
    const porPapel = {};
    for (const p of papeis) {
      if (p && p.papel) porPapel[p.papel] = p;
    }
    let algumEscolhivel = false;
    for (const papel of ['programa', 'dados', 'modelos']) {
      const p = porPapel[papel];
      const campo = $('dirs-campo-' + papel);
      const escolhivel = !!(p && p.escolhivel === true);
      algumEscolhivel = algumEscolhivel || escolhivel;
      campo.classList.toggle('hidden', !escolhivel);
      // Não apaga o que a pessoa está digitando se a vista for repintada
      // (troca de idioma) enquanto o campo está em foco.
      if (escolhivel && document.activeElement !== campo) {
        campo.value = p && p.caminho ? String(p.caminho) : '';
      }
      texto($('dirs-fixacao-' + papel), rotuloFixacaoDirs(p));
    }
    mostrar($('dirs-papeis'), true);

    const salvar = $('btn-dirs-salvar');
    salvar.classList.toggle('hidden', codigo === 'informar_origem' || !algumEscolhivel);
    salvar.disabled = !algumEscolhivel;

    if (codigo === 'informar_origem') {
      texto($('dirs-status'), t('dirs_informar_origem'));
      mostrar($('dirs-status'), true);
      mostrar($('dirs-erro'), false);
      texto($('dirs-erro'), '');
      return;
    }
    if (codigo === 'corrigir_diretorios') {
      texto($('dirs-erro'), t('dirs_corrigir', { motivo: rotuloMotivoDirs(v.motivo) }));
      mostrar($('dirs-erro'), true);
      texto($('dirs-status'), t('dirs_status_corrigir'));
      mostrar($('dirs-status'), true);
      return;
    }
    mostrar($('dirs-erro'), false);
    texto($('dirs-erro'), '');
    texto($('dirs-status'), codigo === 'ok' ? t('dirs_ok') : t('dirs_definir'));
    mostrar($('dirs-status'), true);
  }

  async function verDiretorios() {
    const botao = $('btn-dirs-ver');
    botao.disabled = true;
    mostrar($('dirs-erro'), false);
    texto($('dirs-erro'), '');
    try {
      const invoke = ponte();
      const vista = await invoke('setup_diretorios_vista');
      ultimaVistaDirs = vista || {};
      pintarDiretorios(ultimaVistaDirs);
    } catch (erro) {
      texto($('dirs-erro'), t('erro_dirs', { msg: mensagem(erro) }));
      mostrar($('dirs-erro'), true);
    } finally {
      botao.disabled = false;
    }
  }

  function destinosDaTela() {
    const campos = {
      programa: $('dirs-campo-programa').value.trim(),
      dados: $('dirs-campo-dados').value.trim(),
      modelos: $('dirs-campo-modelos').value.trim(),
    };
    // Papel fixo vem do core, nunca do campo (que nem existe): o documento
    // gravado continua descrevendo o caminho real do gerenciador.
    const papeis = (ultimaVistaDirs && ultimaVistaDirs.papeis) || [];
    for (const p of papeis) {
      if (p && p.escolhivel !== true && p.caminho) campos[p.papel] = String(p.caminho);
    }
    return campos;
  }

  async function salvarDiretorios() {
    const botao = $('btn-dirs-salvar');
    botao.disabled = true;
    mostrar($('dirs-erro'), false);
    texto($('dirs-erro'), '');
    try {
      const invoke = ponte();
      const escolhas = await invoke('setup_escolhas_ler');
      if (!escolhas) throw new Error(t('dirs_sem_escolhas'));
      const novas = Object.assign({}, escolhas, { destino: destinosDaTela() });
      await invoke('setup_escolhas_gravar', { escolhas: novas });
      const vista = await invoke('setup_diretorios_vista');
      ultimaVistaDirs = vista || {};
      pintarDiretorios(ultimaVistaDirs);
    } catch (erro) {
      texto($('dirs-erro'), t('erro_dirs_salvar', { msg: mensagem(erro) }));
      mostrar($('dirs-erro'), true);
    } finally {
      botao.disabled = false;
    }
  }

  window.addEventListener('DOMContentLoaded', function () {
    $('btn-dirs-ver').addEventListener('click', verDiretorios);
    $('btn-dirs-salvar').addEventListener('click', salvarDiretorios);
  });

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
        asset: asset,
        assinaturaUrl: pedido.assinatura_url || null,
        base: programa,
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
    $('btn-download-retomar').addEventListener('click', retomarDownload);
    $('btn-download-resolver').addEventListener('click', resolverArtefato);
    if (window.__TAURI__ && window.__TAURI__.event && window.__TAURI__.event.listen) {
      window.__TAURI__.event.listen('setup://download', function (evento) {
        const p = (evento && evento.payload) || {};
        pintarProgresso(p.baixados, p.total);
      });
      // Vista derivada do `Download` real (#2085, S02): dirige fase, falta e
      // os botões. Um `null` (nenhum download nesta sessão) não apaga a tela.
      window.__TAURI__.event.listen('setup://download-vista', function (evento) {
        pintarExecucao(evento && evento.payload);
      });
    }
  }

  window.addEventListener('DOMContentLoaded', ligarDownload);

  // ---- Instalação do artefato baixado (#2085, S103) ----------------------
  // Dois cliques, nunca um: `setup_instalacao_preparar` confere a assinatura
  // publicada e devolve a ação autenticada com o identificador do preparo que
  // o Rust guardou; `setup_instalacao_executar` recebe só esse identificador
  // (nunca programa/argumentos) e só é oferecido quando a ação não exige
  // elevação. O preparo é de uso único: depois de executar, prepara de novo. Ação com elevação
  // ganha o botão do passo aprovado (`setup_instalacao_elevar`), que recebe só o mesmo
  // identificador: o executor comum recusa `eleva: true`, então a tela nunca oferece executar
  // para ela. Sem esse gesto, instalar na pasta do sistema (Windows/macOS) era um beco sem saída.

  let artefatoVerificado = null;
  let acaoPreparada = null;

  function liberarInstalacao(pedido) {
    artefatoVerificado = {
      asset: pedido.asset || '',
      artefato: pedido.destino,
      assinaturaUrl: pedido.assinaturaUrl || null,
      base: pedido.base || null,
    };
    acaoPreparada = null;
    mostrar($('instalar-acao'), false);
    mostrar($('instalar-erro'), false);
    texto($('instalar-erro'), '');
    texto($('instalar-status'), '');
    mostrar($('instalar-status'), false);
    mostrar($('btn-instalar-executar'), false);
    mostrar($('btn-instalar-elevar'), false);
    mostrar($('btn-instalar-preparar'), true);
  }

  function descreverAcao(acao) {
    if (!acao) return '';
    const argumentos = Array.isArray(acao.argumentos) ? acao.argumentos.join(' ') : '';
    if (acao.tipo === 'rodar') {
      return t('inst_acao_rodar', { programa: acao.programa, argumentos: argumentos });
    }
    if (acao.tipo === 'copiar') return t('inst_acao_copiar');
    if (acao.tipo === 'montar') {
      return t('inst_acao_montar', { programa: acao.programa, argumentos: argumentos });
    }
    return '';
  }

  async function prepararInstalacao() {
    const botao = $('btn-instalar-preparar');
    botao.disabled = true;
    mostrar($('instalar-erro'), false);
    texto($('instalar-erro'), '');
    try {
      if (!artefatoVerificado) {
        throw new Error(t('erro_sem_artefato'));
      }
      const invoke = ponte();
      const acao = await invoke('setup_instalacao_preparar', {
        asset: artefatoVerificado.asset,
        artefato: artefatoVerificado.artefato,
        assinaturaUrl: artefatoVerificado.assinaturaUrl,
      });
      acaoPreparada = acao || null;
      texto($('instalar-acao-texto'), descreverAcao(acaoPreparada));
      mostrar($('instalar-acao'), true);
      if (acaoPreparada && acaoPreparada.eleva) {
        texto($('instalar-status'), t('inst_eleva'));
        mostrar($('instalar-status'), true);
        mostrar($('btn-instalar-executar'), false);
        mostrar($('btn-instalar-elevar'), true);
      } else {
        texto($('instalar-status'), t('inst_preparado'));
        mostrar($('instalar-status'), true);
        mostrar($('btn-instalar-elevar'), false);
        mostrar($('btn-instalar-executar'), true);
      }
    } catch (erro) {
      acaoPreparada = null;
      mostrar($('instalar-acao'), false);
      mostrar($('btn-instalar-executar'), false);
      mostrar($('btn-instalar-elevar'), false);
      mostrar($('instalar-status'), false);
      texto(
        $('instalar-erro'),
        t('erro_instalar', { msg: erro && erro.message ? erro.message : erro }),
      );
      mostrar($('instalar-erro'), true);
    } finally {
      botao.disabled = false;
    }
  }

  async function executarInstalacao() {
    const botao = $('btn-instalar-executar');
    botao.disabled = true;
    mostrar($('instalar-erro'), false);
    texto($('instalar-erro'), '');
    texto($('instalar-status'), t('inst_executando'));
    mostrar($('instalar-status'), true);
    try {
      if (!artefatoVerificado || !acaoPreparada) {
        throw new Error(t('erro_sem_artefato'));
      }
      const invoke = ponte();
      const preparo = acaoPreparada.preparo;
      // Uso único no Rust: a mesma prova não executa duas vezes.
      acaoPreparada = null;
      mostrar(botao, false);
      const executado = await invoke('setup_instalacao_executar', {
        preparo: preparo,
        base: artefatoVerificado.base,
      });
      const tipo = executado && executado.tipo;
      if (tipo === 'copiado') {
        texto($('instalar-status'), t('inst_ok_copiado', { destino: executado.destino || '' }));
      } else if (tipo === 'montado') {
        texto($('instalar-status'), t('inst_ok_montado'));
      } else {
        texto($('instalar-status'), t('inst_ok_rodado'));
      }
    } catch (erro) {
      texto(
        $('instalar-erro'),
        t('erro_instalar', { msg: erro && erro.message ? erro.message : erro }),
      );
      mostrar($('instalar-erro'), true);
    } finally {
      botao.disabled = false;
    }
  }

  async function elevarInstalacao() {
    const botao = $('btn-instalar-elevar');
    botao.disabled = true;
    mostrar($('instalar-erro'), false);
    texto($('instalar-erro'), '');
    texto($('instalar-status'), t('inst_elevando'));
    mostrar($('instalar-status'), true);
    try {
      if (!acaoPreparada || !acaoPreparada.preparo) {
        throw new Error(t('erro_sem_artefato'));
      }
      const invoke = ponte();
      const preparo = acaoPreparada.preparo;
      // Uso único no Rust: o mesmo preparo não eleva duas vezes.
      acaoPreparada = null;
      mostrar(botao, false);
      await invoke('setup_instalacao_elevar', { preparo: preparo });
      texto($('instalar-status'), t('inst_ok_elevado'));
    } catch (erro) {
      texto(
        $('instalar-erro'),
        t('erro_elevar', { msg: erro && erro.message ? erro.message : erro }),
      );
      mostrar($('instalar-erro'), true);
    } finally {
      botao.disabled = false;
    }
  }

  function ligarInstalacao() {
    $('btn-instalar-preparar').addEventListener('click', prepararInstalacao);
    $('btn-instalar-executar').addEventListener('click', executarInstalacao);
    $('btn-instalar-elevar').addEventListener('click', elevarInstalacao);
  }

  window.addEventListener('DOMContentLoaded', ligarInstalacao);
  // ---- Provedor online (#2089/S06) -----------------------------------------
  // A tela não inventa serviço nem método: o catálogo e a classificação vêm
  // do core pela casca. Só a resposta completa do modelo escolhido aparece
  // como sucesso; qualquer outro desfecho mostra o motivo.
  let ultimoCatalogo = null;
  let ultimoRelatorio = null;

  function rotuloServico(id) {
    return t('provedor_' + id);
  }

  function rotuloMetodo(id) {
    return id === 'navegador_oficial' ? t('metodo_navegador') : t('metodo_chave');
  }

  function opcaoAtual() {
    if (!Array.isArray(ultimoCatalogo)) return null;
    const id = $('provedor-servico').value;
    return ultimoCatalogo.find(function (o) { return o.provedor === id; }) || null;
  }

  function preencherSelect(el, itens, rotulo, valorAtual) {
    el.innerHTML = '';
    itens.forEach(function (id) {
      const op = document.createElement('option');
      op.value = id;
      op.textContent = rotulo(id);
      if (id === valorAtual) op.selected = true;
      el.appendChild(op);
    });
  }

  function pintarMetodos(primeiroDoServico) {
    const opcao = opcaoAtual();
    const metodo = $('provedor-metodo');
    if (!opcao) { metodo.innerHTML = ''; return; }
    // Trocar de servico volta ao primeiro metodo que o contrato oferece para
    // ele; manter o metodo anterior so quando ainda for oferecido pelo novo
    // servico (repintura de idioma e pos-teste nao mexem na escolha).
    const atual = !primeiroDoServico && metodo.value && opcao.metodos.indexOf(metodo.value) >= 0
      ? metodo.value
      : opcao.metodos[0];
    preencherSelect(metodo, opcao.metodos, rotuloMetodo, atual);
    const aceitaChave = opcao.metodos.indexOf('chave_api') >= 0;
    const metodoAtual = metodo.value;
    const mostraChave = metodoAtual === 'chave_api';
    mostrar($('provedor-chave-campo'), mostraChave);
    const aviso = $('provedor-aviso');
    texto(aviso, mostraChave ? '' : t('provedor_navegador_indisponivel'));
    mostrar(aviso, !mostraChave);
    $('btn-provedor-testar').disabled = !mostraChave || !aceitaChave;
  }

  function renderizarCatalogo(catalogo, valorServico, valorMetodo) {
    ultimoCatalogo = Array.isArray(catalogo) ? catalogo : [];
    const servico = $('provedor-servico');
    const ids = ultimoCatalogo.map(function (o) { return o.provedor; });
    if (!ids.length) return;
    const atual = ids.indexOf(valorServico) >= 0 ? valorServico : ids[0];
    preencherSelect(servico, ids, rotuloServico, atual);
    $('provedor-metodo').value = valorMetodo || '';
    pintarMetodos();
  }

  async function carregarProvedores() {
    try {
      const invoke = ponte();
      const catalogo = await invoke('setup_provedor_opcoes');
      renderizarCatalogo(catalogo, $('provedor-servico').value, $('provedor-metodo').value);
    } catch (erro) {
      texto($('provedor-erro'), t('provedor_catalogo_falhou', { msg: mensagem(erro) }));
      mostrar($('provedor-erro'), true);
    }
  }

  function pintarRelatorio(relatorio) {
    ultimoRelatorio = relatorio;
    mostrar($('provedor-status'), false);
    mostrar($('provedor-resultado'), true);
    texto($('provedor-veredito'), relatorio.proved ? t('provedor_ok') : t('provedor_falhou'));
    $('provedor-veredito-card').classList.toggle('estado-ok', !!relatorio.proved);
    $('provedor-veredito-card').classList.toggle('estado-insuficiente', !relatorio.proved);
    const resposta = relatorio.conteudo
      ? t('provedor_resposta', { texto: relatorio.conteudo })
      : (relatorio.motivo || '');
    texto($('provedor-resposta'), resposta);
    const etapas = $('provedor-etapas');
    etapas.innerHTML = '';
    [
      ['credencial', 'provedor_etapa_credencial'],
      ['acesso', 'provedor_etapa_acesso'],
      ['inferencia', 'provedor_etapa_inferencia'],
    ].forEach(function (par) {
      const li = document.createElement('li');
      li.textContent = (relatorio[par[0]] ? '✓ ' : '✗ ') + t(par[1]);
      li.style.color = relatorio[par[0]] ? 'var(--garra-ok)' : 'var(--garra-warn)';
      etapas.appendChild(li);
    });
  }

  async function testarProvedor() {
    const opcao = opcaoAtual();
    if (!opcao) return;
    const modelo = $('provedor-modelo').value.trim();
    const autenticacao = $('provedor-metodo').value;
    const chave = $('provedor-chave').value;
    mostrar($('provedor-erro'), false);
    if (!modelo) {
      texto($('provedor-erro'), t('provedor_modelo_vazio'));
      mostrar($('provedor-erro'), true);
      return;
    }
    if (autenticacao === 'chave_api' && !chave.trim()) {
      texto($('provedor-erro'), t('provedor_chave_vazia'));
      mostrar($('provedor-erro'), true);
      return;
    }
    // `ultimaEscolha` não é usada: a escolha vai direto no invoke abaixo.
    const botao = $('btn-provedor-testar');
    botao.disabled = true;
    mostrar($('provedor-resultado'), false);
    texto($('provedor-status'), t('provedor_status'));
    mostrar($('provedor-status'), true);
    try {
      const invoke = ponte();
      const relatorio = await invoke('setup_provedor_testar', {
        provedor: opcao.provedor,
        autenticacao: autenticacao,
        modelo: modelo,
        chave: chave,
      });
      pintarRelatorio(relatorio || { proved: false, motivo: '' });
      // A prova recebe a chave e a descarta no core: sem guardar aqui, teste
      // verde e app sem credencial depois do reinicio (#2087, S04-an). Só
      // guarda o que passou; chave reprovada não vira credencial.
      if (relatorio && relatorio.proved && autenticacao === 'chave_api') {
        await guardarChaveDoProvedor(opcao.provedor, autenticacao, chave);
      }
    } catch (erro) {
      mostrar($('provedor-status'), false);
      texto($('provedor-erro'), t('erro_provedor', { msg: mensagem(erro) }));
      mostrar($('provedor-erro'), true);
    } finally {
      $('provedor-chave').value = '';
      botao.disabled = false;
      pintarMetodos();
    }
  }

  // Guarda a chave que acabou de passar na prova (#2087, S04-an). A casca não
  // devolve o valor: a resposta é o relato (`gravado`/`substituido`/
  // `ja_gravada`) e o estado relido sem segredo. Falha aqui é dita como falha
  // de guarda — o teste continua aprovado, a credencial não.
  async function guardarChaveDoProvedor(provedor, autenticacao, chave) {
    const aviso = $('provedor-credencial');
    mostrar(aviso, false);
    texto(aviso, '');
    aviso.classList.remove('erro');
    try {
      const invoke = ponte();
      const resposta = await invoke('setup_provedor_credencial_gravar', {
        provedor: provedor,
        autenticacao: autenticacao,
        chave: chave,
      });
      texto(aviso, t('provedor_credencial_guardada'));
      mostrar(aviso, true);
      // O relato é diagnóstico curto e estável; o texto da tela carrega o
      // significado, não o código.
      aviso.dataset.relato = (resposta && resposta.relato) || 'gravado';
    } catch (erro) {
      texto(aviso, t('provedor_credencial_erro', { msg: mensagem(erro) }));
      mostrar(aviso, true);
      aviso.classList.add('erro');
      delete aviso.dataset.relato;
    }
  }

  // ---- WhatsApp na tela (#2091, S25) --------------------------------------
  // O QR e o estado vem do core/casca (`setup_canais_whatsapp_*`); a tela so
  // desenha a matriz e repassa o numero digitado. Regras travadas pelos testes:
  //   1. reabrir a tela com pareamento em andamento redesenha o QR;
  //   2. parear exige numero e a escolha explicita do modo (proprio/dedicado):
  //      a casca recusa modo desconhecido e a tela nao escolhe por ninguem.
  //      `confirmoExterno` NAO vai: e a confirmacao do #1824 para gravar na
  //      config de outra instalacao, e o pareamento com gateway de fora e
  //      recusado sempre — marca-la aqui seria um consentimento que o texto
  //      da tela nao pede;
  //   3. QR novo (expiracao) chega por `setup://wa-estado` e redesenha;
  //   4. falha mostra o codigo e o botao vira "Reconectar";
  //   5. cancelar limpa a matriz — nunca sobra QR de um vinculo morto.

  let ultimaWa = null;
  // O erro fica guardado como chave + valores, nao como texto: trocar de
  // idioma repinta a mensagem em vez de apaga-la (mesma regra do Telegram).
  let ultimoErroWa = null;
  // So a tela sabe que foi a pessoa quem cancelou: a vista do core nao tem
  // codigo de cancelamento — `cancelar()` zera `ativo` e o QR e deixa a fase
  // como estava.
  let waCanceladoAqui = false;

  function desenharMatrizWa(qr) {
    const canvas = $('canais-wa-qr');
    const ctx = canvas.getContext('2d');
    const modulos = qr && Array.isArray(qr.modulos) ? qr.modulos : [];
    ctx.fillStyle = '#ffffff';
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    if (!modulos.length) return;
    const quiet = 4;
    // O lado sai do que sera desenhado (as linhas), nao de `largura`: se os
    // dois divergirem a matriz nao vaza do canvas.
    const total = modulos.length + quiet * 2;
    const cell = Math.floor(canvas.width / total);
    if (cell < 1) return;
    const origem = Math.floor((canvas.width - cell * total) / 2) + quiet * cell;
    ctx.fillStyle = '#000000';
    for (let y = 0; y < modulos.length; y++) {
      const linha = modulos[y] || '';
      for (let x = 0; x < linha.length && x < modulos.length; x++) {
        if (linha[x] === '1') ctx.fillRect(origem + x * cell, origem + y * cell, cell, cell);
      }
    }
  }

  // O canvas guarda bitmap depois de escondido: esconder o elemento nao apaga
  // o QR que ja foi desenhado. Material transitorio que saiu da tela sai do
  // canvas tambem — nao fica legivel no DOM depois do uso/cancelamento.
  function limparMatrizWa() {
    const canvas = $('canais-wa-qr');
    const ctx = canvas.getContext('2d');
    ctx.fillStyle = '#ffffff';
    ctx.fillRect(0, 0, canvas.width, canvas.height);
  }

  function pintarErroWa() {
    const caixa = $('canais-wa-erro');
    if (!ultimoErroWa) {
      mostrar(caixa, false);
      return;
    }
    texto(caixa, t(ultimoErroWa.chave, ultimoErroWa.valores));
    mostrar(caixa, true);
  }

  function erroWa(chave, valores) {
    ultimoErroWa = { chave, valores };
    pintarErroWa();
  }

  // `manterErro` e so para a repintura de idioma: uma vista nova (resposta de
  // comando ou evento da casca) substitui o erro que estava na tela.
  function pintarWa(vista, manterErro) {
    ultimaWa = vista || null;
    if (!manterErro) ultimoErroWa = null;
    const caixa = $('canais-wa');
    const qr = $('canais-wa-qr');
    const iniciar = $('btn-canais-wa-iniciar');
    const cancelar = $('btn-canais-wa-cancelar');

    if (!vista) {
      mostrar(caixa, false);
      mostrar(qr, false);
      limparMatrizWa();
      mostrar(cancelar, false);
      iniciar.textContent = t('btn_wa_iniciar');
      pintarErroWa();
      return;
    }

    mostrar(caixa, true);
    // Reabrir com vinculo em andamento devolve o modo dele ao seletor — mas
    // so quando o seletor ainda esta vazio. Toda vista traz `modo`, inclusive
    // a de cada QR novo: sobrescrever sempre desfaria, a cada QR, a troca que
    // a pessoa acabou de fazer para reconectar em outro modo.
    const seletorModo = $('canais-wa-modo');
    if (!seletorModo.value && (vista.modo === 'proprio' || vista.modo === 'dedicado')) {
      seletorModo.value = vista.modo;
    }
    mostrar(qr, Boolean(vista.qr));
    if (vista.qr) desenharMatrizWa(vista.qr);
    else limparMatrizWa();

    const falha = vista.fase === 'falhou';
    // `estado` e o campo autoritativo do canal: um vinculo ja concluido
    // sobrevive a um novo pareamento cancelado (`Vinculo::cancelar`), e a tela
    // nao pode trocar "conectado" por "cancelado" nesse caso.
    const concluido = vista.fase === 'concluido' ||
      (!vista.ativo && !falha && vista.estado === 'conectado');
    // Parado sem concluir nem falhar: a pessoa cancelou, ou a casca diz que
    // nao ha pareamento rodando. A tela nao pode seguir dizendo "conectando".
    const parado = !vista.ativo && !falha && !concluido;
    iniciar.textContent = falha ? t('btn_wa_reconectar') : t('btn_wa_iniciar');
    mostrar(cancelar, Boolean(vista.ativo));

    let status;
    if (falha) {
      status = t('wa_falhou', { codigo: vista.codigo_falha || '' });
    } else if (concluido) {
      status = t('wa_concluido');
    } else if (parado) {
      status = waCanceladoAqui ? t('wa_cancelado') : t('wa_parado');
    } else if (vista.fase === 'aguardando_qr' && vista.qr) {
      status = t('wa_qr_contagem', { tentativa: vista.qr.tentativa, max: vista.qr.max });
      // A marca vem da casca e ja se limpa no QR seguinte: a tela so repete.
      if (vista.qr_expirou === true) status += ' — ' + t('wa_qr_expirou');
    } else {
      // `conectando` e `autenticado`: leu o QR, mas o vinculo so vale no
      // `concluido`.
      status = t('wa_aguardando');
    }
    texto($('canais-wa-status'), status);

    if (falha) {
      ultimoErroWa = { chave: 'wa_falhou', valores: { codigo: vista.codigo_falha || '' } };
    }
    pintarErroWa();
  }

  async function iniciarWa() {
    const botao = $('btn-canais-wa-iniciar');
    const numero = $('canais-wa-numero').value.trim();
    if (!numero) {
      erroWa('wa_sem_numero');
      return;
    }
    const modo = $('canais-wa-modo').value;
    if (modo !== 'proprio' && modo !== 'dedicado') {
      erroWa('wa_sem_modo');
      return;
    }
    botao.disabled = true;
    try {
      const invoke = ponte();
      const vista = await invoke('setup_canais_whatsapp_iniciar', { numero, modo });
      waCanceladoAqui = false;
      pintarWa(vista);
    } catch (erro) {
      erroWa('erro_wa_iniciar', { msg: mensagem(erro) });
    } finally {
      botao.disabled = false;
    }
  }

  async function cancelarWa() {
    const botao = $('btn-canais-wa-cancelar');
    botao.disabled = true;
    try {
      const invoke = ponte();
      const vista = await invoke('setup_canais_whatsapp_cancelar');
      waCanceladoAqui = true;
      pintarWa(vista);
    } catch (erro) {
      erroWa('erro_wa_cancelar', { msg: mensagem(erro) });
    } finally {
      botao.disabled = false;
    }
  }

  async function lerWa() {
    try {
      const invoke = ponte();
      // Sem pareamento a casca devolve `null`, nao erro: rejeicao aqui e
      // ponte ausente ou comando recusado, e isso a pessoa precisa ver.
      pintarWa(await invoke('setup_canais_whatsapp_estado'));
    } catch (erro) {
      erroWa('erro_wa_estado', { msg: mensagem(erro) });
    }
  }

  function assinarEventosWa() {
    if (!window.__TAURI__ || !window.__TAURI__.event || !window.__TAURI__.event.listen) return;
    window.__TAURI__.event.listen('setup://wa-estado', function (e) { pintarWa(e.payload); });
    // Um processo de pareamento acabou. O evento so traz o codigo de saida,
    // sem dizer DE QUAL processo: reiniciar o pareamento mata o anterior, e o
    // fim dele chega com o novo ja rodando. A tela nao tem como saber, entao
    // nao inventa estado — pergunta a casca, que e quem tem o vinculo.
    window.__TAURI__.event.listen('setup://wa-fim', function () { lerWa(); });
  }

  // ---- Repintura ao trocar de idioma (#2086/S03) --------------------------
  // Trocar a lingua repinta o que ja estava na tela, nunca apaga resultado.
  function repintar() {
    if (ultimoDiagnostico) {
      pintar(ultimoDiagnostico);
      $('btn-verificar').textContent = t('btn_verificar_novo');
    }
    if (ultimoErroVerificar) {
      texto($('verificar-erro'), t('erro_verificar', { msg: ultimoErroVerificar }));
    }
    if (ultimoPreparo) pintarPreparo(ultimoPreparo);
    if (ultimoPicker) renderizarOpcoes(ultimoPicker);
    if (ultimoResumo) pintarResumo(ultimoResumo);
    if (ultimaNuvem) pintarNuvem(ultimaNuvem);
    if (ultimaCredencial) pintarCredenciais(ultimaCredencial);
    if (ultimaMigracao) pintarMigracao(ultimaMigracao);
    if (ultimaVistaDirs) pintarDiretorios(ultimaVistaDirs);
    pintarWa(ultimaWa, true);
    if (ultimoBotTelegram) pintarBotTelegram(ultimoBotTelegram);
    if (ultimoErroTelegram) pintarErroTelegram(ultimoErroTelegram);
    if (ultimaAssociacao) pintarAssociacaoTelegram(ultimaAssociacao);
    if (ultimoGuiaPareamento) pintarPareamento();
    if (ultimoCatalogo) {
      renderizarCatalogo(ultimoCatalogo, $('provedor-servico').value, $('provedor-metodo').value);
    }
    if (ultimoRelatorio) pintarRelatorio(ultimoRelatorio);
    pintarRetomada(ultimoCheckpoint);
    if (ultimaVistaDeps) pintarDeps(ultimaVistaDeps);
    if (depsNaoSeAplica) pintarDepsNaoSeAplica();
    if (ultimoErroDeps) {
      texto($('deps-erro'), t('erro_deps', { msg: ultimoErroDeps }));
      mostrar($('deps-erro'), true);
    }
    if (ultimoConvite) pintarConvite(ultimoConvite);
    if (ultimoErroTeste) {
      texto($('teste-erro'), ultimoErroTeste);
      mostrar($('teste-erro'), true);
    }
    if (ultimoResultadoConversa) pintarResultadoConversa(ultimoResultadoConversa);
  }

  function idiomaInicial() {
    try {
      const rascunho = window.localStorage.getItem(CHAVE_RASCUNHO);
      if (idiomaValido(rascunho)) return rascunho;
    } catch (_) {
      // sem localStorage
    }
    return 'pt_br';
  }

  window.addEventListener('DOMContentLoaded', function () {
    aplicarIdioma(idiomaInicial());
    window.GarraIdioma.aoTrocar(repintar);
    $('setup-idioma').addEventListener('change', aoEscolherIdioma);
    $('btn-verificar').addEventListener('click', verificar);
    $('btn-preparar').addEventListener('click', preparar);
    $('btn-plano').addEventListener('click', conferirPlano);
    $('btn-deps').addEventListener('click', conferirDeps);
    $('btn-canais-resumo').addEventListener('click', resumoDosCanais);
    $('btn-canais-telegram-verificar').addEventListener('click', verificarBotDoTelegram);
    $('btn-canais-telegram-parear').addEventListener('click', parearBotDoTelegram);
    $('btn-canais-telegram-cancelar').addEventListener('click', cancelarPareamento);
    $('btn-nuvem-atualizar').addEventListener('click', lerNuvem);
    $('btn-nuvem-conectar').addEventListener('click', conectarNuvem);
    $('btn-nuvem-concluir').addEventListener('click', concluirNuvem);
    $('btn-nuvem-renovar').addEventListener('click', renovarNuvem);
    $('btn-nuvem-desconectar').addEventListener('click', desconectarNuvem);
    $('btn-nuvem-confirmar-instancia').addEventListener('click', confirmarTrocaDeInstancia);
    $('btn-credenciais-atualizar').addEventListener('click', lerCredenciais);
    $('btn-credenciais-migrar').addEventListener('click', migrarLegado);
    $('btn-credenciais-desbloquear').addEventListener('click', desbloquearCredenciais);
    $('btn-credenciais-restaurar').addEventListener('click', restaurarCredenciais);
    $('btn-credenciais-desbloquear-so').addEventListener('click', desbloquearNoSistema);
    // Enter no campo de senha é o gesto natural: mesma rotina do botão.
    $('credenciais-senha').addEventListener('keydown', function (evento) {
      if (evento.key === 'Enter') {
        evento.preventDefault();
        desbloquearCredenciais();
      }
    });
    $('provedor-servico').addEventListener('change', function () { pintarMetodos(true); });
    $('provedor-metodo').addEventListener('change', function () { pintarMetodos(); });
    $('btn-provedor-testar').addEventListener('click', testarProvedor);
    $('btn-canais-wa-iniciar').addEventListener('click', iniciarWa);
    $('btn-canais-wa-cancelar').addEventListener('click', cancelarWa);
    $('btn-teste-convidar').addEventListener('click', convidarParaTeste);
    $('btn-teste-validar').addEventListener('click', validarConversa);
    habilitarTeste();
    lerIdiomaDoCore();
    lerCheckpoint();
    mostrar($('nuvem-em-breve'), !NUVEM_DISPONIVEL);
    mostrar($('nuvem-controles'), NUVEM_DISPONIVEL);
    if (NUVEM_DISPONIVEL) lerNuvem();
    // Migração do legado primeiro: é ela que enche o cofre que o estado lê.
    migrarLegado().finally(lerCredenciais);
    carregarCanais();
    lerAssociacaoDoTelegram();
    carregarProvedores();
    assinarEventosWa();
    lerWa();
  });
})();
