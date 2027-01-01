/**
 * Garra Setup (#2086, S03) — textos da tela em EN, PT-BR, ES e FR.
 *
 * Uma unica fonte para a copia da tela `setup.html`. O idioma escolhido mora
 * em `Escolhas.idioma` (core, #2084) — este modulo apenas desenha; quem grava
 * e le e a casca (`setup_escolhas_ler`/`setup_escolhas_gravar`), chamada por
 * `setup.js`. Nada aqui sonda, decide ou persiste por conta propria.
 *
 * Regras travadas pelos testes (`tests/setup.spec.ts`):
 *   1. todo idioma de [`Idioma::TODOS`] do core tem todas as chaves — chave
 *      ausente nunca vira texto vazio silencioso (cai no PT-BR e loga);
 *   2. trocar o idioma NAO apaga resultado ja exibido: a tela repinta o que
 *      tinha com os rotulos novos;
 *   3. o `lang` do <html> acompanha o idioma escolhido.
 *
 * Script externo por causa da CSP `script-src 'self'` do app (#1636 F3).
 */
(function () {
  'use strict';

  const PT_BR = {
    marca: 'Garra · Setup',
    retomada_titulo: 'Retomar instalação interrompida',
    retomada_retomar_de: 'Retomar a partir de: {etapa}',
    retomada_estado_validado: 'validada',
    retomada_estado_aguardando_acao: 'aguardando ação',
    retomada_estado_em_andamento: 'em andamento',
    retomada_estado_falhou: 'falhou',
    retomada_estado_cancelado: 'cancelada',
    idioma_rotulo: 'Idioma',
    erro_sem_ponte: 'interface sem a ponte do aplicativo',
    etapa_idioma: 'Idioma',
    etapa_destino: 'Destino',
    etapa_preparacao: 'Preparação',
    etapa_inteligencia: 'Inteligência',
    etapa_identidade: 'Identidade',
    etapa_canal: 'Canal',
    etapa_teste: 'Teste de conversa',

    verificar_titulo: 'Verificar meu computador',
    verificar_intro:
      'Vamos ler memória, placa de vídeo e disco livre deste computador e dizer ' +
      'qual modelo local cabe aqui. Nada é baixado nesta etapa.',
    verificar_status: 'Sondando o computador…',
    card_proc: 'Processador',
    card_gpu: 'Placa de vídeo',
    card_disco: 'Disco livre',
    card_mem: 'Memória para o modelo',
    card_modelo: 'Modelo sugerido',
    btn_verificar: 'Verificar meu computador',
    btn_verificar_novo: 'Verificar de novo',
    erro_verificar:
      'Não foi possível verificar este computador: {msg}. Tente de novo; se ' +
      'continuar, abra o Garra da linha de comando.',

    cap_ok: 'OK',
    cap_ausente: 'Não encontrado',
    cap_insuficiente: 'Insuficiente',
    cap_desconhecida: 'Não foi possível medir',
    nivel_recomendado: 'Recomendado',
    nivel_possivel: 'Possível, com pouca margem',
    nivel_insuficiente: 'Não cabe neste computador',
    nivel_desconhecido: 'Não foi possível concluir',
    mem_detalhe_ok: 'limite usado para escolher o modelo',
    mem_detalhe_ausente: 'memória não informada pela sonda',
    rec_nenhum: 'Nenhum modelo do catálogo cabe neste computador.',
    rec_nenhum_detalhe: 'As dimensões acima explicam o motivo.',
    rec_detalhe_baixar: 'para baixar',
    rec_detalhe_contexto: 'tokens de contexto',

    atualizar_titulo: 'Atualizar o Garra',
    atualizar_intro:
      'Se o Garra já está instalado, esta etapa lê o que a instalação anterior ' +
      'deixou pronto — sem repetir idioma, destino nem nome. Nada é trocado aqui.',
    preparar_status: 'Lendo o que a instalação anterior deixou pronto…',
    card_herdadas: 'Já herdado da instalação anterior',
    card_mudou: 'Mudou desde a última vez',
    btn_preparar: 'Preparar atualização',
    preparo_resumo_ok: 'Pronto: a atualização não vai pedir {itens} de novo.',
    preparo_resumo_nada: 'A atualização já estava preparada; nada mudou desde a última leitura.',

    plano_titulo: 'Plano antes do download',
    plano_intro:
      'O plano mostra cada passo, o download e o espaço em disco — incluindo ' +
      'a cópia de backup numa atualização — antes de qualquer byte ser baixado.',
    btn_plano: 'Conferir o plano',
    plano_status: 'Montando o plano da instalação…',
    plano_passos: 'Passos na ordem',
    plano_totais: 'Download e disco',
    plano_estimado:
      'O custo instalado é uma estimativa para cima: o manifesto publica só o ' +
      'tamanho comprimido do arquivo.',
    plano_espaco: 'Espaço em disco',
    plano_falta_rotulo: 'Falta espaço',
    plano_cabe: 'Cabe: {disponivel} livres no destino.',
    plano_nao_cabe: 'Não cabe nos {disponivel} livres do destino.',
    plano_falta_texto: 'Faltam {falta}. Libere esse espaço antes de baixar.',
    plano_totais_texto:
      'Download {download}; disco {disco}; pico com backup {pico}.',
    plano_passo_custo: 'download {download}, disco {disco}',
    plano_passo_eleva: 'pede administrador',
    plano_passo_destrutivo: 'remove o que existe',
    erro_plano:
      'Não foi possível montar o plano: {msg}. Nada foi baixado; confira o ' +
      'destino e tente de novo.',
    passo_remover_anterior: 'Remover a instalação anterior',
    passo_baixar: 'Baixar o artefato oficial',
    passo_verificar_artefato: 'Conferir checksum e assinatura',
    passo_instalar_pacote_nativo: 'Instalar o pacote nativo',
    passo_substituir_binario: 'Copiar o binário para o destino',
    passo_criar_atalho: 'Criar o atalho',
    deps_titulo: 'Dependências do pacote',
    deps_intro:
      'O pacote nativo precisa de bibliotecas do sistema. Esta etapa mede o que ' +
      'falta para o formato que a release publica — e só mostra o comando; quem ' +
      'executa é você, no terminal.',
    btn_deps: 'Conferir dependências',
    deps_status: 'Medindo as dependências do sistema…',
    deps_estado_rotulo: 'Estado do preparo',
    deps_estado_completo: 'Tudo pronto para este formato',
    deps_estado_bloqueado: 'Faltam pacotes do sistema',
    deps_estado_nao_medido: 'Não foi possível medir este sistema',
    deps_estado_nao_se_aplica: 'Este pacote não usa o preparo de dependências',
    deps_nao_se_aplica:
      'O artefato desta plataforma não é .deb, .rpm nem AppImage, então não há ' +
      'dependências de gerenciador a medir. Nada a instalar aqui.',
    deps_faltando_rotulo: 'Faltam para este formato',
    deps_opcionais_rotulo: 'Opcionais: degradam recurso, não bloqueiam',
    deps_comando_rotulo: 'Comando para você rodar',
    deps_comando_aviso:
      'Esta tela não executa o comando: instalar pacote do sistema pede ' +
      'administrador, e quem decide isso é você.',
    deps_alternativa_rotulo: 'Alternativa sem instalar pacote',
    deps_resumo_completo: 'Nada falta: as dependências obrigatórias estão presentes.',
    deps_resumo_completo_opcionais:
      'Nada bloqueia a instalação. Opcionais ausentes: {itens}.',
    deps_resumo_bloqueado:
      'Faltam {quantos} pacote(s): {itens}. Rode o comando acima e confira de novo.',
    deps_resumo_nao_medido:
      'Não foi possível ler os pacotes deste sistema; isto não quer dizer que ' +
      'falte algum. Confira com o gerenciador da sua distribuição antes de instalar.',
    deps_resumo_desconhecido: 'Estado não reconhecido pela tela: {estado}',
    deps_motivo_gerenciador_nao_identificado:
      'O gerenciador de pacotes desta distribuição não foi identificado.',
    deps_motivo_listagem_falhou: 'A leitura dos pacotes instalados não terminou.',
    deps_motivo_listagem_vazia: 'O gerenciador respondeu sem lista de pacotes.',
    deps_motivo_outro: 'Motivo informado pelo aplicativo: {codigo}',
    erro_deps:
      'Não foi possível conferir as dependências: {msg}. Nada foi instalado; ' +
      'tente de novo.',
    erro_preparar:
      'Não foi possível preparar a atualização: {msg}. Tente de novo; se continuar, ' +
      'use o Garra da linha de comando.',
    div_versao: 'A instalação registrada é {registrada} e a encontrada agora é {encontrada}.',
    div_destino: 'A pasta do programa não está mais no disco.',
    div_config: 'A configuração não foi encontrada no destino.',
    div_processo: 'O Garra já está rodando: feche-o antes de atualizar.',
    div_credencial_perdida: 'A credencial do provedor não está mais no cofre (estado: {estado}). Configure de novo.',
    div_credencial_bloqueada: 'O cofre está trancado: desbloqueie para usar a credencial guardada de novo.',
    div_cofre_ilegivel: 'O cofre recusou a leitura da credencial: verifique as permissões do chaveiro e tente de novo.',
    div_reinicio: 'O computador foi reiniciado desde a última etapa.{modo} A credencial continua no cofre; se estiver trancado, desbloqueie para usá-la.',
    div_reinicio_servico: ' O Garra subiu como serviço do sistema: o cofre do usuário pode chegar trancado.',
    div_outro: 'Mudança não reconhecida: {tipo}',

    dl_titulo: 'Baixar e instalar',
    dl_intro:
      'O download pode ser retomado e cancelado; o que já veio fica guardado ' +
      'para a próxima tentativa. Nada é executado antes do checksum conferir.',
    dl_artefato: 'Artefato oficial',
    dl_rotulo: 'Download',
    btn_dl_resolver: 'Obter o artefato oficial',
    btn_dl_cancelar: 'Cancelar download',
    dl_status: 'Baixando o artefato oficial…',
    dl_cancelando:
      'Cancelando o download; o que já veio fica para a próxima tentativa…',
    dl_interrompido: 'Download interrompido.',
    dl_progresso: '{feito} de {total} ({pct}%)',
    erro_download:
      'O download falhou: {msg}. Tente de novo; o que já veio fica guardado.',
    erro_cancelar_download: 'Não foi possível cancelar: {msg}.',
    dl_acao_reabrir: 'feche a janela e abra o Garra de novo',
    dl_ok_verificado: 'Download verificado',
    dl_ok_concluido: 'Download concluído',
    dl_retomado: 'retomado do parcial',
    exe_fase_baixando: 'Baixando…',
    exe_fase_cancelado: 'Download cancelado — o parcial fica para retomar',
    exe_fase_falhou: 'O download parou — o parcial fica para retomar',
    exe_fase_verificando: 'Verificando o arquivo baixado',
    exe_falta: 'Faltam {falta}',
    exe_verificando: 'Falta conferir a integridade do arquivo',
    btn_dl_retomar: 'Retomar download',

    inst_titulo: 'Instalar',
    inst_intro:
      'A instalação só acontece com o artefato verificado e a assinatura ' +
      'conferida; nada roda antes disso. Etapas que precisam de administrador ' +
      'ficam para um passo aprovado, nunca escondidas num clique.',
    btn_inst_preparar: 'Conferir a assinatura e preparar',
    inst_acao: 'Ação autenticada',
    btn_inst_executar: 'Instalar agora',
    btn_inst_elevar: 'Elevar e instalar',
    inst_acao_rodar: 'Executar {programa} {argumentos}',
    inst_acao_copiar: 'Copiar o artefato para a pasta do programa',
    inst_acao_montar: 'Montar a imagem com {programa} {argumentos}',
    inst_eleva:
      'Esta etapa precisa de administrador: nada foi executado. Ela espera o ' +
      'passo de elevação aprovado.',
    inst_preparado: 'Assinatura conferida. Pronto para instalar.',
    inst_executando: 'Instalando…',
    inst_ok_rodado: 'Instalador executado; siga o que ele mostrar.',
    inst_ok_copiado: 'Instalado em {destino}.',
    inst_ok_montado: 'Imagem montada para o próximo passo.',
    inst_elevando: 'Pedindo elevação ao sistema…',
    inst_ok_elevado: 'Elevação concluída; siga o que o instalador mostrar.',
    erro_instalar: 'Não foi possível instalar: {msg}.',
    erro_elevar: 'A elevação não foi concluída: {msg}.',
    erro_sem_artefato: 'baixe e verifique o artefato antes de instalar',

    canais_titulo: 'Canais',
    canais_intro:
      'O chat do aplicativo sempre funciona. Marque Telegram ou WhatsApp se ' +
      'quiser conversar por lá; canal marcado fica pendente até conectar, e só ' +
      'uma conversa de verdade aprova a etapa.',
    canais_status: 'Lendo os canais disponíveis…',
    btn_canais_resumo: 'Ver resumo dos canais',
    card_etapa_canais: 'Etapa de canais',
    canal_chat_local: 'Chat do aplicativo',
    canal_telegram: 'Telegram',
    canal_whatsapp: 'WhatsApp',
    canal_det_chat: 'Sempre disponível, não precisa de conta.',
    canal_det_telegram: 'Precisa de um bot seu no Telegram.',
    canal_det_whatsapp: 'Precisa parear um número.',
    est_nao_config: 'Não configurado',
    est_pendente: 'Pendente',
    est_conectado: 'Conectado, falta a conversa',
    est_aprovada: 'Conversa aprovada',
    wa_titulo: 'WhatsApp',
    wa_intro:
      'O WhatsApp pareia por um QR que aparece aqui dentro — nada de instalar ' +
      'Node ou abrir terminal. Antes de parear, diga se o número é o seu ' +
      'próprio ou um número dedicado ao Garra.',
    wa_numero_rotulo: 'Número do WhatsApp',
    wa_modo_rotulo: 'Este número é',
    wa_modo_escolha: 'Escolha…',
    wa_modo_proprio: 'Meu próprio número',
    wa_modo_dedicado: 'Um número dedicado ao Garra',
    wa_sem_modo: 'Diga se o número é o seu próprio ou um dedicado ao Garra antes de parear.',
    wa_qr_expirou: 'O QR anterior expirou; este é um QR novo.',
    wa_qr_rotulo: 'Leia o QR no WhatsApp',
    wa_qr_contagem: 'QR {tentativa} de {max}',
    wa_aguardando: 'Conectando ao WhatsApp…',
    wa_concluido: 'WhatsApp conectado',
    wa_falhou: 'O pareamento falhou ({codigo}). Gere um QR novo para tentar de novo.',
    wa_cancelado: 'Pareamento cancelado.',
    wa_parado: 'O pareamento parou sem concluir. Inicie de novo para gerar um QR.',
    wa_sem_numero: 'Informe o número do WhatsApp antes de parear.',
    btn_wa_iniciar: 'Iniciar pareamento',
    btn_wa_reconectar: 'Reconectar',
    btn_wa_cancelar: 'Cancelar pareamento',
    erro_wa_iniciar: 'Não foi possível iniciar o pareamento: {msg}',
    erro_wa_cancelar: 'Não foi possível cancelar o pareamento: {msg}',
    erro_wa_estado: 'Não foi possível ler o estado do pareamento: {msg}',
    resumo_so_chat: 'Tudo pronto: o Garra fica só no chat do aplicativo.',
    resumo_pendencia: 'Ainda falta conectar os canais marcados antes de aprovar esta etapa.',
    resumo_nenhum: 'Nenhum canal externo escolhido.',
    erro_canais_listar: 'Não foi possível listar os canais: {msg}.',
    erro_canais_resumo: 'Não foi possível ler o resumo dos canais: {msg}.',
    telegram_titulo: 'Bot do Telegram',
    telegram_intro:
      'Se quiser conversar por um bot seu no Telegram, cole aqui o token que o ' +
      'BotFather entregou. A verificação consulta o próprio Telegram; o token ' +
      'não é mostrado de volta na tela.',
    telegram_rotulo_token: 'Token do bot',
    btn_telegram_verificar: 'Verificar bot',
    telegram_bot_verificado: 'Bot verificado',
    telegram_bot_confirmado_usuario: 'Bot @{usuario} confirmado.',
    telegram_bot_confirmado: 'Bot confirmado.',
    telegram_associacao_ativa: 'Associação ativa com @{usuario}.',
    telegram_associacao_recomecar: 'A associação gravada não pôde ser lida; refaça o pareamento.',
    btn_telegram_parear: 'Parear no Telegram',
    btn_telegram_cancelar: 'Cancelar pareamento',
    telegram_pareamento_titulo: 'Pareamento do bot',
    telegram_pareamento_abrir: 'Abrir conversa do bot',
    telegram_pareamento_prazo: 'Vale por {minutos} min; {tentativas} tentativa(s) restante(s).',
    telegram_pareamento_aguardando: 'Aguardando o /start no bot. O Garra confere sozinho.',
    telegram_pareamento_associado: 'Bot pareado e associação gravada.',
    telegram_pareamento_associado_nao_gravado: 'Bot pareado, mas a associação não foi gravada.',
    telegram_pareamento_encerrado: 'Pareamento encerrado: {motivo} Refaça o pareamento.',
    telegram_motivo_codigo_fraco: 'o código é curto demais.',
    telegram_motivo_codigo_divergente: 'o código não confere com o que foi enviado.',
    telegram_motivo_chat_nao_privado: 'a conversa precisa ser privada.',
    telegram_motivo_remetente_bot: 'a mensagem partiu de um bot.',
    telegram_motivo_ja_associado: 'este bot já tem um dono.',
    telegram_motivo_expirado: 'o código expirou.',
    telegram_motivo_esgotado: 'as tentativas acabaram.',
    telegram_motivo_cancelado: 'o pareamento foi cancelado.',
    telegram_falha_leitura_rede: 'O Telegram não respondeu (rede); a próxima consulta segue.',
    telegram_falha_leitura_status: 'O Telegram recusou a consulta (status); a próxima consulta segue.',
    telegram_falha_leitura_formato:
      'O Telegram respondeu em formato inesperado; a próxima consulta segue.',
    telegram_falha_leitura_recusado: 'O Telegram recusou a leitura; a próxima consulta segue.',
    telegram_persistencia_falhou:
      'O pareamento terminou, mas não foi possível gravar a associação; refaça o pareamento.',
    erro_telegram_pareamento: 'Não foi possível abrir o pareamento: {msg}.',
    erro_telegram_pulso: 'A consulta do pareamento falhou: {msg}.',
    erro_telegram_cancelar: 'Não foi possível cancelar o pareamento: {msg}.',
    erro_telegram_vazio: 'Informe o token do bot antes de verificar.',
    erro_telegram: 'Não foi possível verificar o token: {msg}.',
    valor_desconhecido: 'desconhecida',

    provedor_titulo: 'Provedor online',
    provedor_resultado_rotulo: 'Teste do modelo',
    provedor_intro:
      'Escolha quem responde e teste o modelo de verdade: só a resposta completa ' +
      'do modelo escolhido conta. Chave salva ou primeiro token não bastam.',
    provedor_servico_rotulo: 'Serviço',
    provedor_metodo_rotulo: 'Autenticação',
    provedor_modelo_rotulo: 'Modelo',
    provedor_chave_rotulo: 'Chave de API',
    btn_provedor_testar: 'Testar o modelo',
    provedor_status: 'Testando o modelo escolhido…',
    provedor_ok: 'Modelo respondeu',
    provedor_falhou: 'O modelo não respondeu',
    provedor_etapa_credencial: 'Credencial',
    provedor_etapa_acesso: 'Acesso ao modelo',
    provedor_etapa_inferencia: 'Resposta completa',
    provedor_resposta: 'Resposta: {texto}',
    provedor_modelo_vazio: 'Informe o modelo antes de testar.',
    provedor_chave_vazia: 'Informe a chave de API antes de testar.',
    provedor_credencial_guardada:
      'Chave guardada no chaveiro do sistema. O app continua conectado depois de reiniciar.',
    provedor_credencial_erro:
      'A chave passou no teste, mas não foi guardada: {msg}.',
    provedor_navegador_indisponivel:
      'O login pelo navegador ainda não está nesta tela; use a chave de API por enquanto.',
    provedor_catalogo_falhou: 'Não foi possível listar os provedores: {msg}.',
    erro_provedor: 'Não foi possível testar o provedor: {msg}.',
    provedor_chatgpt: 'ChatGPT (login no navegador)',
    provedor_openai: 'OpenAI (API)',
    provedor_claude: 'Claude (API Anthropic)',
    provedor_openrouter: 'OpenRouter',
    metodo_chave: 'Chave de API',
    metodo_navegador: 'Login no navegador',

    teste_titulo: 'Teste de conversa',
    teste_intro: 'O canal só é aprovado por uma conversa de verdade: inicie o teste, envie ao Garra a mensagem com o identificador e valide quando a resposta chegar. A tela não declara o canal nem o desfecho — ambos vêm do vínculo gravado e da evidência que o canal registra.',
    teste_convite_rotulo: 'Envie esta mensagem ao Garra',
    teste_espera: 'Depois de enviar, aguarde a resposta do Garra no mesmo chat e clique em validar.',
    teste_status: 'Validando a conversa…',
    btn_teste_convidar: 'Iniciar teste de conversa',
    btn_teste_validar: 'Validar conversa',
    teste_resultado_rotulo: 'Conversa de teste',
    teste_ok: 'Teste de conversa validado',
    teste_etapa_ausente: 'A casca respondeu, mas a etapa do teste de conversa não está validada no checkpoint; nada foi aprovado.',
    teste_erro_convidar: 'Não foi possível iniciar o teste: {msg}',
    teste_erro_validar: 'Não foi possível validar a conversa: {msg}',
    nuvem_titulo: 'Garra Cloud',
    nuvem_em_breve: 'Em breve',
    nuvem_em_breve_texto:
      'A conexão com o Garra Cloud ainda não está disponível. Use um provedor online ou um modelo local.',
    nuvem_intro:
      'A conexão com o Garra Cloud só vale com a conta, a instância e o modelo ' +
      'autorizados. Esta tela mostra o estado que o aplicativo conhece.',
    card_conexao: 'Conexão',
    nuvem_atualizar_texto: 'Atualize o aplicativo para falar com a versão atual do serviço.',
    btn_nuvem_ler: 'Ler estado da conexão',
    btn_nuvem_desconectar: 'Desconectar e trocar de conta',
    btn_nuvem_conectar: 'Conectar ao Garra Cloud',
    btn_nuvem_confirmar_instancia: 'Confirmar troca de instância',
    erro_nuvem_confirmar: 'Não foi possível confirmar a troca de instância: {msg}.',
    btn_nuvem_concluir: 'Concluir conexão',
    nuvem_confirmacao: 'Conta {conta} · instância {instancia} · modelo(s) {modelos}',
    nuvem_prazo: 'Sessão válida por mais {minutos} min.',
    btn_nuvem_renovar: 'Renovar sessão',
    nuvem_renovar_falhou: 'Não foi possível renovar a sessão: {msg}.',
    erro_nuvem: 'Não foi possível ler o estado da conexão: {msg}.',
    erro_nuvem_conectar: 'Não foi possível conectar ao Garra Cloud: {msg}',
    nuvem_desconectado: 'Sem conexão',
    nuvem_aguardando_navegador: 'Aguardando o navegador',
    nuvem_aguardando_conta: 'Aguardando confirmação da conta',
    nuvem_conectada: 'Conectado',
    nuvem_expirado: 'Conexão expirada',
    nuvem_cancelada: 'Conexão cancelada',
    nuvem_indisponivel: 'Serviço indisponível',
    nuvem_contrato: 'Atualização necessária',
    nuvem_conta_diferente: 'Outra conta conectada',
    nuvem_outra_instancia: 'Conta em outra instância',
    nuvem_logout_nao_persistido: 'Logout só neste aplicativo',
    nuvem_conectada_nao_persistida: 'Conectado, mas não salvo',
    nuvem_desconhecido: 'Estado desconhecido',
    nuvem_link_rotulo: 'Link de conexão (abra no navegador)',
    credenciais_titulo: 'Credencial protegida',
    credenciais_intro:
      'A credencial do Garra Cloud mora no chaveiro do sistema, nunca em texto ' +
      'aberto. Esta tela mostra o estado que o aplicativo consegue ler agora.',
    card_credencial: 'Credencial',
    btn_credenciais_ler: 'Ler estado da credencial',
    erro_credenciais: 'Não foi possível ler o estado da credencial: {msg}.',
    credenciais_coletar_aviso:
      'Informar uma credencial nova ainda é feito pelo Garra; esta tela só lê o estado.',
    cred_cofre_bloqueado: 'Chaveiro trancado',
    cred_cofre_ausente: 'Sem chaveiro no sistema',
    cred_cofre_sem_permissao: 'Sem permissão no chaveiro',
    cred_cofre_sessao_usuario: 'Sessão do usuário',
    cred_credencial_configurada: 'Credencial guardada',
    cred_credencial_expirada: 'Credencial vencida',
    cred_credencial_nao_configurada: 'Sem credencial',
    cred_credencial_ilegivel: 'Credencial ilegível',
    cred_credencial_restauravel: 'Cópia confirmada',
    btn_credenciais_restaurar: 'Restaurar do backup',
    erro_credenciais_restauracao: 'Não foi possível restaurar a cópia confirmada: {msg}.',
    cred_desconhecido: 'Estado desconhecido',
    credenciais_senha_rotulo: 'Senha do cofre criptografado',
    credenciais_senha_ajuda:
      'A senha abre o cofre só neste computador. Ela não é gravada nem enviada a lugar nenhum.',
    btn_credenciais_desbloquear: 'Desbloquear cofre',
    btn_credenciais_desbloquear_so: 'Desbloquear no sistema',
    cred_desbloqueio_so_nao_concluido:
      'O sistema não concluiu o desbloqueio: o cofre segue trancado. Tente de novo ou abra o chaveiro do sistema.',
    erro_credenciais_desbloqueio: 'Não foi possível desbloquear o cofre: {msg}.',
    cred_senha_incorreta: 'Senha incorreta. O cofre continua trancado e intacto.',
    cred_senha_diretorio_invalido:
      'O diretório do cofre não pôde ser restrito ao dono. Nada foi alterado.',
    cred_senha_arquivo_ilegivel: 'O arquivo do cofre não pôde ser lido. Nada foi alterado.',
    cred_senha_nao_se_aplica: 'Este sistema usa o chaveiro do SO; a senha do cofre próprio não se aplica.',
    cred_senha_invalida: 'A senha precisa ser texto.',
    cred_senha_vazia: 'Digite a senha do cofre.',
    cred_migracao_rotulo: 'Configuração anterior',
    cred_migracao_importadas: '{n} chave(s) de provedor importada(s) do config.yml anterior',
    cred_migracao_ja_presentes: 'Já estavam no cofre: {nomes}',
    cred_migracao_config_alheia:
      'O config.yml desta pasta pertence a outra instalação do Garra ({versao}); nada foi importado nem alterado.',
    btn_credenciais_migrar: 'Importar de novo',
    erro_credenciais_migracao:
      'Não foi possível importar a configuração anterior: {msg}. Se o cofre está ' +
      'trancado, desbloqueie e tente de novo.',

    dirs_titulo: 'Diretórios',
    dirs_intro:
      'Programa, dados e modelos são três diretórios distintos. Em pacote nativo, ' +
      'o caminho do programa e dos dados é do gerenciador; os modelos continuam seus.',
    btn_dirs_ver: 'Ver diretórios',
    btn_dirs_salvar: 'Salvar diretórios',
    dirs_papel_programa: 'Diretório do programa',
    dirs_papel_dados: 'Diretório de dados e configuração',
    dirs_papel_modelos: 'Diretório dos modelos',
    dirs_fixacao_livre: 'escolhido por você nesta tela',
    dirs_fixacao_gerenciador: 'caminho do gerenciador de pacotes ({gerenciador}) — o upgrade é dele',
    dirs_fixacao_indefinida: 'origem desconhecida: nada será prometido',
    dirs_fixacao_desconhecida: 'fixação não informada pelo aplicativo',
    dirs_definir: 'programa, dados e modelos são três diretórios separados',
    dirs_ok: 'diretórios conferidos: programa, dados e modelos separados',
    dirs_status_corrigir: 'corrija os diretórios antes de continuar',
    dirs_informar_origem: 'informe de onde vem a instalação antes de escolher diretórios',
    dirs_sem_escolhas: 'o Setup ainda não tem escolhas gravadas',
    dirs_corrigir: 'os diretórios não foram aceitos: {motivo}.',
    dirs_motivo_vazio: 'todo diretório precisa de um caminho',
    dirs_motivo_relativo: 'o caminho precisa ser absoluto',
    dirs_motivo_nao_normalizado: 'o caminho tem trecho de navegação (..)',
    dirs_motivo_iguais: 'os caminhos não podem ser iguais',
    dirs_motivo_sobreposto: 'um diretório não pode conter outro',
    dirs_motivo_desconhecido: 'motivo não informado pelo aplicativo',
    erro_dirs: 'não foi possível ler os diretórios: {msg}.',
    erro_dirs_salvar: 'não foi possível salvar os diretórios: {msg}.',
  };

  const EN = {
    marca: 'Garra · Setup',
    retomada_titulo: 'Resume interrupted installation',
    retomada_retomar_de: 'Resume from: {etapa}',
    retomada_estado_validado: 'validated',
    retomada_estado_aguardando_acao: 'waiting for action',
    retomada_estado_em_andamento: 'in progress',
    retomada_estado_falhou: 'failed',
    retomada_estado_cancelado: 'cancelled',
    idioma_rotulo: 'Language',
    erro_sem_ponte: 'interface without the app bridge',
    etapa_idioma: 'Language',
    etapa_destino: 'Destination',
    etapa_preparacao: 'Preparation',
    etapa_inteligencia: 'Intelligence',
    etapa_identidade: 'Identity',
    etapa_canal: 'Channel',
    etapa_teste: 'Conversation test',

    verificar_titulo: 'Check my computer',
    verificar_intro:
      'We will read this computer’s memory, graphics card and free disk space and tell you ' +
      'which local model fits here. Nothing is downloaded at this step.',
    verificar_status: 'Probing the computer…',
    card_proc: 'Processor',
    card_gpu: 'Graphics card',
    card_disco: 'Free disk',
    card_mem: 'Memory for the model',
    card_modelo: 'Suggested model',
    btn_verificar: 'Check my computer',
    btn_verificar_novo: 'Check again',
    erro_verificar:
      'This computer could not be checked: {msg}. Try again; if it persists, ' +
      'run Garra from the command line.',

    cap_ok: 'OK',
    cap_ausente: 'Not found',
    cap_insuficiente: 'Insufficient',
    cap_desconhecida: 'Could not measure',
    nivel_recomendado: 'Recommended',
    nivel_possivel: 'Possible, with little headroom',
    nivel_insuficiente: 'Does not fit this computer',
    nivel_desconhecido: 'Could not determine',
    mem_detalhe_ok: 'limit used to choose the model',
    mem_detalhe_ausente: 'memory not reported by the probe',
    rec_nenhum: 'No catalog model fits this computer.',
    rec_nenhum_detalhe: 'The dimensions above explain why.',
    rec_detalhe_baixar: 'to download',
    rec_detalhe_contexto: 'context tokens',

    atualizar_titulo: 'Update Garra',
    atualizar_intro:
      'If Garra is already installed, this step reads what the previous installation ' +
      'left ready — no re-asking language, location or name. Nothing is changed here.',
    preparar_status: 'Reading what the previous installation left ready…',
    card_herdadas: 'Already inherited from the previous installation',
    card_mudou: 'Changed since last time',
    btn_preparar: 'Prepare update',
    preparo_resumo_ok: 'Ready: the update will not ask for {itens} again.',
    preparo_resumo_nada: 'The update was already prepared; nothing changed since the last read.',

    plano_titulo: 'Plan before the download',
    plano_intro:
      'The plan shows each step, the download and the disk space — including ' +
      'the backup copy on an update — before any byte is downloaded.',
    btn_plano: 'Check the plan',
    plano_status: 'Building the installation plan…',
    plano_passos: 'Steps in order',
    plano_totais: 'Download and disk',
    plano_estimado:
      'The installed cost is an upper estimate: the manifest publishes only ' +
      'the compressed size of the file.',
    plano_espaco: 'Disk space',
    plano_falta_rotulo: 'Not enough space',
    plano_cabe: 'Fits: {disponivel} free at the destination.',
    plano_nao_cabe: 'Does not fit in the {disponivel} free at the destination.',
    plano_falta_texto: 'Missing {falta}. Free that space before downloading.',
    plano_totais_texto:
      'Download {download}; disk {disco}; peak with backup {pico}.',
    plano_passo_custo: 'download {download}, disk {disco}',
    plano_passo_eleva: 'needs administrator',
    plano_passo_destrutivo: 'removes what exists',
    erro_plano:
      'The plan could not be built: {msg}. Nothing was downloaded; check the ' +
      'destination and try again.',
    passo_remover_anterior: 'Remove the previous installation',
    passo_baixar: 'Download the official artifact',
    passo_verificar_artefato: 'Verify checksum and signature',
    passo_instalar_pacote_nativo: 'Install the native package',
    passo_substituir_binario: 'Copy the binary to the destination',
    passo_criar_atalho: 'Create the shortcut',
    deps_titulo: 'Package dependencies',
    deps_intro:
      'The native package needs system libraries. This step measures what is ' +
      'missing for the format the release publishes — and only shows the ' +
      'command; you run it in the terminal.',
    btn_deps: 'Check dependencies',
    deps_status: 'Measuring system dependencies…',
    deps_estado_rotulo: 'Preparation status',
    deps_estado_completo: 'Everything is ready for this format',
    deps_estado_bloqueado: 'System packages are missing',
    deps_estado_nao_medido: 'This system could not be measured',
    deps_estado_nao_se_aplica: 'This package does not use the dependency preparation',
    deps_nao_se_aplica:
      'The artifact for this platform is not .deb, .rpm or AppImage, so there ' +
      'are no package-manager dependencies to measure. Nothing to install here.',
    deps_faltando_rotulo: 'Missing for this format',
    deps_opcionais_rotulo: 'Optional: degrade a feature, do not block',
    deps_comando_rotulo: 'Command for you to run',
    deps_comando_aviso:
      'This screen does not run the command: installing a system package needs ' +
      'administrator rights, and that decision is yours.',
    deps_alternativa_rotulo: 'Alternative without installing a package',
    deps_resumo_completo: 'Nothing missing: the required dependencies are present.',
    deps_resumo_completo_opcionais:
      'Nothing blocks the install. Optional packages missing: {itens}.',
    deps_resumo_bloqueado:
      '{quantos} package(s) missing: {itens}. Run the command above and check again.',
    deps_resumo_nao_medido:
      'The packages on this system could not be read; that does not mean any ' +
      'are missing. Check with your distribution package manager before installing.',
    deps_resumo_desconhecido: 'State not recognised by the screen: {estado}',
    deps_motivo_gerenciador_nao_identificado:
      'The package manager of this distribution was not identified.',
    deps_motivo_listagem_falhou: 'Reading the installed packages did not finish.',
    deps_motivo_listagem_vazia: 'The package manager answered without a package list.',
    deps_motivo_outro: 'Reason reported by the application: {codigo}',
    erro_deps:
      'Dependencies could not be checked: {msg}. Nothing was installed; try again.',
    erro_preparar:
      'The update could not be prepared: {msg}. Try again; if it persists, ' +
      'use Garra from the command line.',
    div_versao: 'The recorded installation is {registrada} and the one found now is {encontrada}.',
    div_destino: 'The program folder is no longer on disk.',
    div_config: 'The configuration was not found in the destination.',
    div_processo: 'Garra is already running: close it before updating.',
    div_credencial_perdida: 'The provider credential is no longer in the vault (state: {estado}). Configure it again.',
    div_credencial_bloqueada: 'The vault is locked: unlock it to use the stored credential again.',
    div_cofre_ilegivel: 'The vault refused to read the credential: check the keyring permissions and try again.',
    div_reinicio: 'The computer has restarted since the last step.{modo} The credential is still in the vault; if it is locked, unlock it to keep going.',
    div_reinicio_servico: ' Garra started as a system service: the user vault may come up locked.',
    div_outro: 'Unrecognized change: {tipo}',

    dl_titulo: 'Download and install',
    dl_intro:
      'The download can be resumed and cancelled; what already arrived is kept ' +
      'for the next attempt. Nothing runs before the checksum matches.',
    dl_artefato: 'Official artifact',
    dl_rotulo: 'Download',
    btn_dl_resolver: 'Get the official artifact',
    btn_dl_cancelar: 'Cancel download',
    dl_status: 'Downloading the official artifact…',
    dl_cancelando:
      'Cancelling the download; what already arrived is kept for the next attempt…',
    dl_interrompido: 'Download interrupted.',
    dl_progresso: '{feito} of {total} ({pct}%)',
    erro_download:
      'The download failed: {msg}. Try again; what already arrived is kept.',
    erro_cancelar_download: 'The download could not be cancelled: {msg}.',
    dl_acao_reabrir: 'close the window and open Garra again',
    dl_ok_verificado: 'Download verified',
    dl_ok_concluido: 'Download finished',
    dl_retomado: 'resumed from the partial file',
    exe_fase_baixando: 'Downloading…',
    exe_fase_cancelado: 'Download cancelled — the partial file stays for resuming',
    exe_fase_falhou: 'The download stopped — the partial file stays for resuming',
    exe_fase_verificando: 'Verifying the downloaded file',
    exe_falta: '{falta} left',
    exe_verificando: 'The file integrity still has to be checked',
    btn_dl_retomar: 'Resume download',

    inst_titulo: 'Install',
    inst_intro:
      'Installation only happens with the verified artifact and a checked ' +
      'signature; nothing runs before that. Steps that need administrator ' +
      'rights wait for an approved step, never hidden in a click.',
    btn_inst_preparar: 'Check the signature and prepare',
    inst_acao: 'Authenticated action',
    btn_inst_executar: 'Install now',
    btn_inst_elevar: 'Elevate and install',
    inst_acao_rodar: 'Run {programa} {argumentos}',
    inst_acao_copiar: 'Copy the artifact into the program folder',
    inst_acao_montar: 'Mount the image with {programa} {argumentos}',
    inst_eleva:
      'This step needs administrator rights: nothing was run. It waits for ' +
      'the approved elevation step.',
    inst_preparado: 'Signature checked. Ready to install.',
    inst_executando: 'Installing…',
    inst_ok_rodado: 'Installer ran; follow what it shows.',
    inst_ok_copiado: 'Installed at {destino}.',
    inst_ok_montado: 'Image mounted for the next step.',
    inst_elevando: 'Asking the system for elevation…',
    inst_ok_elevado: 'Elevation completed; follow what the installer shows.',
    erro_instalar: 'Could not install: {msg}.',
    erro_elevar: 'Elevation did not complete: {msg}.',
    erro_sem_artefato: 'download and verify the artifact before installing',

    canais_titulo: 'Channels',
    canais_intro:
      'The app chat always works. Select Telegram or WhatsApp if you want to ' +
      'chat there; a selected channel stays pending until connected, and only ' +
      'a real conversation approves this step.',
    canais_status: 'Reading available channels…',
    btn_canais_resumo: 'Show channel summary',
    card_etapa_canais: 'Channel step',
    canal_chat_local: 'App chat',
    canal_telegram: 'Telegram',
    canal_whatsapp: 'WhatsApp',
    canal_det_chat: 'Always available, no account needed.',
    canal_det_telegram: 'Needs your own bot on Telegram.',
    canal_det_whatsapp: 'Needs a paired number.',
    est_nao_config: 'Not configured',
    est_pendente: 'Pending',
    est_conectado: 'Connected, conversation missing',
    est_aprovada: 'Conversation approved',
    wa_titulo: 'WhatsApp',
    wa_intro:
      'WhatsApp pairs through a QR shown right here — no Node install and no ' +
      'terminal. Before pairing, say whether the number is your own or one ' +
      'dedicated to Garra.',
    wa_numero_rotulo: 'WhatsApp number',
    wa_modo_rotulo: 'This number is',
    wa_modo_escolha: 'Choose…',
    wa_modo_proprio: 'My own number',
    wa_modo_dedicado: 'A number dedicated to Garra',
    wa_sem_modo: 'Say whether the number is your own or one dedicated to Garra before pairing.',
    wa_qr_expirou: 'The previous QR expired; this is a new one.',
    wa_qr_rotulo: 'Scan the QR in WhatsApp',
    wa_qr_contagem: 'QR {tentativa} of {max}',
    wa_aguardando: 'Connecting to WhatsApp…',
    wa_concluido: 'WhatsApp connected',
    wa_falhou: 'Pairing failed ({codigo}). Generate a new QR to try again.',
    wa_cancelado: 'Pairing cancelled.',
    wa_parado: 'Pairing stopped before finishing. Start again to get a QR.',
    wa_sem_numero: 'Enter the WhatsApp number before pairing.',
    btn_wa_iniciar: 'Start pairing',
    btn_wa_reconectar: 'Reconnect',
    btn_wa_cancelar: 'Cancel pairing',
    erro_wa_iniciar: 'Could not start pairing: {msg}',
    erro_wa_cancelar: 'Could not cancel pairing: {msg}',
    erro_wa_estado: 'Could not read the pairing state: {msg}',
    resumo_so_chat: 'All set: Garra stays in the app chat only.',
    resumo_pendencia: 'The selected channels still need to be connected before this step is approved.',
    resumo_nenhum: 'No external channel selected.',
    erro_canais_listar: 'The channels could not be listed: {msg}.',
    erro_canais_resumo: 'The channel summary could not be read: {msg}.',
    telegram_titulo: 'Telegram bot',
    telegram_intro:
      'If you want to chat through your own Telegram bot, paste the token ' +
      'BotFather gave you here. The check asks Telegram itself; the token is ' +
      'never shown back on the screen.',
    telegram_rotulo_token: 'Bot token',
    btn_telegram_verificar: 'Verify bot',
    telegram_bot_verificado: 'Bot verified',
    telegram_bot_confirmado_usuario: 'Bot @{usuario} confirmed.',
    telegram_bot_confirmado: 'Bot confirmed.',
    telegram_associacao_ativa: 'Association active with @{usuario}.',
    telegram_associacao_recomecar: 'The saved association could not be read; pair again.',
    btn_telegram_parear: 'Pair on Telegram',
    btn_telegram_cancelar: 'Cancel pairing',
    telegram_pareamento_titulo: 'Bot pairing',
    telegram_pareamento_abrir: 'Open bot chat',
    telegram_pareamento_prazo: 'Valid for {minutos} min; {tentativas} attempt(s) left.',
    telegram_pareamento_aguardando: 'Waiting for /start in the bot. Garra checks by itself.',
    telegram_pareamento_associado: 'Bot paired and association saved.',
    telegram_pareamento_associado_nao_gravado: 'Bot paired, but the association was not saved.',
    telegram_pareamento_encerrado: 'Pairing ended: {motivo} Pair again.',
    telegram_motivo_codigo_fraco: 'the code is too short.',
    telegram_motivo_codigo_divergente: 'the code does not match the one sent.',
    telegram_motivo_chat_nao_privado: 'the chat must be private.',
    telegram_motivo_remetente_bot: 'the message came from a bot.',
    telegram_motivo_ja_associado: 'this bot already has an owner.',
    telegram_motivo_expirado: 'the code expired.',
    telegram_motivo_esgotado: 'the attempts ran out.',
    telegram_motivo_cancelado: 'the pairing was cancelled.',
    telegram_falha_leitura_rede: 'Telegram did not answer (network); the next check continues.',
    telegram_falha_leitura_status: 'Telegram refused the check (status); the next check continues.',
    telegram_falha_leitura_formato:
      'Telegram answered in an unexpected shape; the next check continues.',
    telegram_falha_leitura_recusado: 'Telegram refused the read; the next check continues.',
    telegram_persistencia_falhou:
      'Pairing finished, but the association could not be saved; pair again.',
    erro_telegram_pareamento: 'The pairing could not be opened: {msg}.',
    erro_telegram_pulso: 'The pairing check failed: {msg}.',
    erro_telegram_cancelar: 'Could not cancel the pairing: {msg}.',
    erro_telegram_vazio: 'Enter the bot token before verifying.',
    erro_telegram: 'The token could not be verified: {msg}.',
    valor_desconhecido: 'unknown',

    provedor_titulo: 'Online provider',
    provedor_resultado_rotulo: 'Model test',
    provedor_intro:
      'Pick who answers and test the real model: only the full response of the ' +
      'chosen model counts. A saved key or first token is not enough.',
    provedor_servico_rotulo: 'Service',
    provedor_metodo_rotulo: 'Authentication',
    provedor_modelo_rotulo: 'Model',
    provedor_chave_rotulo: 'API key',
    btn_provedor_testar: 'Test the model',
    provedor_status: 'Testing the chosen model…',
    provedor_ok: 'Model responded',
    provedor_falhou: 'The model did not respond',
    provedor_etapa_credencial: 'Credential',
    provedor_etapa_acesso: 'Model access',
    provedor_etapa_inferencia: 'Full response',
    provedor_resposta: 'Response: {texto}',
    provedor_modelo_vazio: 'Enter the model before testing.',
    provedor_chave_vazia: 'Enter the API key before testing.',
    provedor_credencial_guardada:
      'Key saved in the system keychain. The app stays connected after a restart.',
    provedor_credencial_erro:
      'The key passed the test but was not saved: {msg}.',
    provedor_navegador_indisponivel:
      'Browser login is not on this screen yet; use the API key for now.',
    provedor_catalogo_falhou: 'The providers could not be listed: {msg}.',
    erro_provedor: 'The provider could not be tested: {msg}.',
    provedor_chatgpt: 'ChatGPT (browser login)',
    provedor_openai: 'OpenAI (API)',
    provedor_claude: 'Claude (Anthropic API)',
    provedor_openrouter: 'OpenRouter',
    metodo_chave: 'API key',
    metodo_navegador: 'Browser login',

    teste_titulo: 'Conversation test',
    teste_intro: 'A channel is only approved by a real conversation: start the test, send Garra the message with the identifier, and validate once the reply arrives. The screen declares neither the channel nor the outcome — both come from the saved link and the evidence the channel records.',
    teste_convite_rotulo: 'Send this message to Garra',
    teste_espera: 'After sending, wait for Garra to reply in the same chat and click validate.',
    teste_status: 'Validating the conversation…',
    btn_teste_convidar: 'Start conversation test',
    btn_teste_validar: 'Validate conversation',
    teste_resultado_rotulo: 'Test conversation',
    teste_ok: 'Conversation test validated',
    teste_etapa_ausente: 'The shell answered, but the conversation test stage is not validated in the checkpoint; nothing was approved.',
    teste_erro_convidar: 'Could not start the test: {msg}',
    teste_erro_validar: 'Could not validate the conversation: {msg}',
    nuvem_titulo: 'Garra Cloud',
    nuvem_em_breve: 'Coming soon',
    nuvem_em_breve_texto:
      'The Garra Cloud connection is not available yet. Use an online provider or a local model.',
    nuvem_intro:
      'The Garra Cloud connection is only valid with the authorized account, instance ' +
      'and model. This screen shows the state the app knows.',
    card_conexao: 'Connection',
    nuvem_atualizar_texto: 'Update the app to talk to the current version of the service.',
    btn_nuvem_ler: 'Read connection state',
    btn_nuvem_desconectar: 'Disconnect and switch account',
    btn_nuvem_conectar: 'Connect to Garra Cloud',
    btn_nuvem_confirmar_instancia: 'Confirm instance switch',
    erro_nuvem_confirmar: 'Could not confirm the instance switch: {msg}.',
    btn_nuvem_concluir: 'Complete connection',
    nuvem_confirmacao: 'Account {conta} · instance {instancia} · model(s) {modelos}',
    nuvem_prazo: 'Session valid for another {minutos} min.',
    btn_nuvem_renovar: 'Renew session',
    nuvem_renovar_falhou: 'Could not renew the session: {msg}.',
    erro_nuvem: 'The connection state could not be read: {msg}.',
    erro_nuvem_conectar: 'Could not connect to Garra Cloud: {msg}',
    nuvem_desconectado: 'Not connected',
    nuvem_aguardando_navegador: 'Waiting for the browser',
    nuvem_aguardando_conta: 'Waiting for account confirmation',
    nuvem_conectada: 'Connected',
    nuvem_expirado: 'Connection expired',
    nuvem_cancelada: 'Connection cancelled',
    nuvem_indisponivel: 'Service unavailable',
    nuvem_contrato: 'Update required',
    nuvem_conta_diferente: 'Another account connected',
    nuvem_outra_instancia: 'Account on another instance',
    nuvem_logout_nao_persistido: 'Logout only in this app',
    nuvem_conectada_nao_persistida: 'Connected, but not saved',
    nuvem_desconhecido: 'Unknown state',
    nuvem_link_rotulo: 'Connection link (open it in your browser)',
    credenciais_titulo: 'Protected credential',
    credenciais_intro:
      'The Garra Cloud credential lives in the system keyring, never in plain ' +
      'text. This screen shows the state the app can read right now.',
    card_credencial: 'Credential',
    btn_credenciais_ler: 'Read credential state',
    erro_credenciais: 'Could not read the credential state: {msg}.',
    credenciais_coletar_aviso:
      'Entering a new credential is still done in Garra; this screen only reads the state.',
    cred_cofre_bloqueado: 'Keyring locked',
    cred_cofre_ausente: 'No keyring on this system',
    cred_cofre_sem_permissao: 'No keyring permission',
    cred_cofre_sessao_usuario: 'User session',
    cred_credencial_configurada: 'Credential stored',
    cred_credencial_expirada: 'Credential expired',
    cred_credencial_nao_configurada: 'No credential',
    cred_credencial_ilegivel: 'Unreadable credential',
    cred_credencial_restauravel: 'Confirmed copy',
    btn_credenciais_restaurar: 'Restore from backup',
    erro_credenciais_restauracao: 'Could not restore the confirmed copy: {msg}.',
    cred_desconhecido: 'Unknown state',
    credenciais_senha_rotulo: 'Passphrase for the encrypted vault',
    credenciais_senha_ajuda:
      'The passphrase opens the vault on this computer only. It is never stored or sent anywhere.',
    btn_credenciais_desbloquear: 'Unlock vault',
    btn_credenciais_desbloquear_so: 'Unlock in the system',
    cred_desbloqueio_so_nao_concluido:
      'The system did not complete the unlock: the vault is still locked. Try again or open the system keychain.',
    erro_credenciais_desbloqueio: 'Could not unlock the vault: {msg}.',
    cred_senha_incorreta: 'Wrong passphrase. The vault stays locked and intact.',
    cred_senha_diretorio_invalido:
      'The vault directory could not be restricted to its owner. Nothing was changed.',
    cred_senha_arquivo_ilegivel: 'The vault file could not be read. Nothing was changed.',
    cred_senha_nao_se_aplica: 'This system uses the OS keyring; the own-vault passphrase does not apply.',
    cred_senha_invalida: 'The passphrase must be text.',
    cred_senha_vazia: 'Type the vault passphrase.',
    cred_migracao_rotulo: 'Previous configuration',
    cred_migracao_importadas: '{n} provider key(s) imported from the previous config.yml',
    cred_migracao_ja_presentes: 'Already in the vault: {nomes}',
    cred_migracao_config_alheia:
      'The config.yml in this folder belongs to another Garra installation ({versao}); nothing was imported or changed.',
    btn_credenciais_migrar: 'Import again',
    erro_credenciais_migracao:
      'Could not import the previous configuration: {msg}. If the vault is locked, ' +
      'unlock it and try again.',

    dirs_titulo: 'Directories',
    dirs_intro:
      'Program, data and models are three separate directories. In a native package, ' +
      'the program and data paths belong to the package manager; the models remain yours.',
    btn_dirs_ver: 'Show directories',
    btn_dirs_salvar: 'Save directories',
    dirs_papel_programa: 'program directory',
    dirs_papel_dados: 'data and configuration directory',
    dirs_papel_modelos: 'models directory',
    dirs_fixacao_livre: 'chosen by you on this screen',
    dirs_fixacao_gerenciador: 'path of the package manager ({gerenciador}) — upgrades are its job',
    dirs_fixacao_indefinida: 'unknown origin: nothing will be promised',
    dirs_fixacao_desconhecida: 'fixation not reported by the application',
    dirs_definir: 'program, data and models are three separate directories',
    dirs_ok: 'directories checked: program, data and models are separate',
    dirs_status_corrigir: 'fix the directories before continuing',
    dirs_informar_origem: 'tell where the installation comes from before choosing directories',
    dirs_sem_escolhas: 'Setup has no saved choices yet',
    dirs_corrigir: 'the directories were not accepted: {motivo}.',
    dirs_motivo_vazio: 'every directory needs a path',
    dirs_motivo_relativo: 'the path must be absolute',
    dirs_motivo_nao_normalizado: 'the path has a navigation segment (..)',
    dirs_motivo_iguais: 'paths cannot be equal',
    dirs_motivo_sobreposto: 'one directory cannot contain another',
    dirs_motivo_desconhecido: 'reason not reported by the application',
    erro_dirs: 'could not read the directories: {msg}.',
    erro_dirs_salvar: 'could not save the directories: {msg}.',
  };

  const ES = {
    marca: 'Garra · Setup',
    retomada_titulo: 'Retomar instalación interrumpida',
    retomada_retomar_de: 'Retomar desde: {etapa}',
    retomada_estado_validado: 'validada',
    retomada_estado_aguardando_acao: 'esperando acción',
    retomada_estado_em_andamento: 'en curso',
    retomada_estado_falhou: 'falló',
    retomada_estado_cancelado: 'cancelada',
    idioma_rotulo: 'Idioma',
    erro_sem_ponte: 'interfaz sin el puente de la aplicación',
    etapa_idioma: 'Idioma',
    etapa_destino: 'Destino',
    etapa_preparacao: 'Preparación',
    etapa_inteligencia: 'Inteligencia',
    etapa_identidade: 'Identidad',
    etapa_canal: 'Canal',
    etapa_teste: 'Prueba de conversación',

    verificar_titulo: 'Comprobar mi computadora',
    verificar_intro:
      'Vamos a leer la memoria, la tarjeta gráfica y el disco libre de esta computadora y ' +
      'decir qué modelo local cabe aquí. No se descarga nada en este paso.',
    verificar_status: 'Sondeando la computadora…',
    card_proc: 'Procesador',
    card_gpu: 'Tarjeta gráfica',
    card_disco: 'Disco libre',
    card_mem: 'Memoria para el modelo',
    card_modelo: 'Modelo sugerido',
    btn_verificar: 'Comprobar mi computadora',
    btn_verificar_novo: 'Comprobar de nuevo',
    erro_verificar:
      'No fue posible comprobar esta computadora: {msg}. Inténtalo de nuevo; si persiste, ' +
      'abre Garra desde la línea de comandos.',

    cap_ok: 'OK',
    cap_ausente: 'No encontrado',
    cap_insuficiente: 'Insuficiente',
    cap_desconhecida: 'No fue posible medir',
    nivel_recomendado: 'Recomendado',
    nivel_possivel: 'Posible, con poco margen',
    nivel_insuficiente: 'No cabe en esta computadora',
    nivel_desconhecido: 'No fue posible concluir',
    mem_detalhe_ok: 'límite usado para elegir el modelo',
    mem_detalhe_ausente: 'memoria no informada por la sonda',
    rec_nenhum: 'Ningún modelo del catálogo cabe en esta computadora.',
    rec_nenhum_detalhe: 'Las dimensiones anteriores explican el motivo.',
    rec_detalhe_baixar: 'para descargar',
    rec_detalhe_contexto: 'tokens de contexto',

    atualizar_titulo: 'Actualizar Garra',
    atualizar_intro:
      'Si Garra ya está instalado, este paso lee lo que la instalación anterior ' +
      'dejó listo — sin repetir idioma, destino ni nombre. Nada se cambia aquí.',
    preparar_status: 'Leyendo lo que la instalación anterior dejó listo…',
    card_herdadas: 'Ya heredado de la instalación anterior',
    card_mudou: 'Cambió desde la última vez',
    btn_preparar: 'Preparar actualización',
    preparo_resumo_ok: 'Listo: la actualización no volverá a pedir {itens}.',
    preparo_resumo_nada: 'La actualización ya estaba preparada; nada cambió desde la última lectura.',

    plano_titulo: 'Plan antes de la descarga',
    plano_intro:
      'El plan muestra cada paso, la descarga y el espacio en disco — incluida ' +
      'la copia de respaldo en una actualización — antes de descargar un byte.',
    btn_plano: 'Revisar el plan',
    plano_status: 'Armando el plan de instalación…',
    plano_passos: 'Pasos en orden',
    plano_totais: 'Descarga y disco',
    plano_estimado:
      'El costo instalado es una estimación por arriba: el manifiesto publica ' +
      'solo el tamaño comprimido del archivo.',
    plano_espaco: 'Espacio en disco',
    plano_falta_rotulo: 'Falta espacio',
    plano_cabe: 'Cabe: {disponivel} libres en el destino.',
    plano_nao_cabe: 'No cabe en los {disponivel} libres del destino.',
    plano_falta_texto: 'Faltan {falta}. Libere ese espacio antes de descargar.',
    plano_totais_texto:
      'Descarga {download}; disco {disco}; pico con respaldo {pico}.',
    plano_passo_custo: 'descarga {download}, disco {disco}',
    plano_passo_eleva: 'pide administrador',
    plano_passo_destrutivo: 'elimina lo existente',
    erro_plano:
      'No fue posible armar el plan: {msg}. Nada se descargó; revise el ' +
      'destino e intente de nuevo.',
    passo_remover_anterior: 'Quitar la instalación anterior',
    passo_baixar: 'Descargar el artefacto oficial',
    passo_verificar_artefato: 'Verificar checksum y firma',
    passo_instalar_pacote_nativo: 'Instalar el paquete nativo',
    passo_substituir_binario: 'Copiar el binario al destino',
    passo_criar_atalho: 'Crear el acceso directo',
    deps_titulo: 'Dependencias del paquete',
    deps_intro:
      'El paquete nativo necesita bibliotecas del sistema. Este paso mide lo que ' +
      'falta para el formato que publica la release — y solo muestra el comando; ' +
      'lo ejecutas tú, en la terminal.',
    btn_deps: 'Verificar dependencias',
    deps_status: 'Midiendo las dependencias del sistema…',
    deps_estado_rotulo: 'Estado de la preparación',
    deps_estado_completo: 'Todo listo para este formato',
    deps_estado_bloqueado: 'Faltan paquetes del sistema',
    deps_estado_nao_medido: 'No se pudo medir este sistema',
    deps_estado_nao_se_aplica: 'Este paquete no usa la preparación de dependencias',
    deps_nao_se_aplica:
      'El artefacto de esta plataforma no es .deb, .rpm ni AppImage, así que no ' +
      'hay dependencias del gestor que medir. Nada que instalar aquí.',
    deps_faltando_rotulo: 'Falta para este formato',
    deps_opcionais_rotulo: 'Opcionales: degradan una función, no bloquean',
    deps_comando_rotulo: 'Comando para que lo ejecutes',
    deps_comando_aviso:
      'Esta pantalla no ejecuta el comando: instalar un paquete del sistema ' +
      'requiere administrador, y esa decisión es tuya.',
    deps_alternativa_rotulo: 'Alternativa sin instalar paquete',
    deps_resumo_completo: 'No falta nada: las dependencias obligatorias están presentes.',
    deps_resumo_completo_opcionais:
      'Nada bloquea la instalación. Opcionales ausentes: {itens}.',
    deps_resumo_bloqueado:
      'Faltan {quantos} paquete(s): {itens}. Ejecuta el comando de arriba y verifica de nuevo.',
    deps_resumo_nao_medido:
      'No se pudieron leer los paquetes de este sistema; eso no significa que ' +
      'falte alguno. Verifica con el gestor de tu distribución antes de instalar.',
    deps_resumo_desconhecido: 'Estado no reconocido por la pantalla: {estado}',
    deps_motivo_gerenciador_nao_identificado:
      'No se identificó el gestor de paquetes de esta distribución.',
    deps_motivo_listagem_falhou: 'La lectura de los paquetes instalados no terminó.',
    deps_motivo_listagem_vazia: 'El gestor respondió sin lista de paquetes.',
    deps_motivo_outro: 'Motivo informado por la aplicación: {codigo}',
    erro_deps:
      'No se pudieron verificar las dependencias: {msg}. Nada se instaló; ' +
      'inténtalo de nuevo.',
    erro_preparar:
      'No fue posible preparar la actualización: {msg}. Inténtalo de nuevo; si persiste, ' +
      'usa Garra desde la línea de comandos.',
    div_versao: 'La instalación registrada es {registrada} y la encontrada ahora es {encontrada}.',
    div_destino: 'La carpeta del programa ya no está en el disco.',
    div_config: 'La configuración no se encontró en el destino.',
    div_processo: 'Garra ya está en ejecución: ciérralo antes de actualizar.',
    div_credencial_perdida: 'La credencial del proveedor ya no está en el cofre (estado: {estado}). Configúrala de nuevo.',
    div_credencial_bloqueada: 'El cofre está bloqueado: desbloquéalo para usar la credencial guardada.',
    div_cofre_ilegivel: 'El cofre rechazó la lectura de la credencial: revisa los permisos del llavero e inténtalo de nuevo.',
    div_reinicio: 'El equipo se reinició desde el último paso.{modo} La credencial sigue en el cofre; si está bloqueado, desbloquéalo para continuar.',
    div_reinicio_servico: ' Garra arrancó como servicio del sistema: el cofre del usuario puede llegar bloqueado.',
    div_outro: 'Cambio no reconocido: {tipo}',

    dl_titulo: 'Descargar e instalar',
    dl_intro:
      'La descarga se puede reanudar y cancelar; lo que ya llegó se guarda ' +
      'para el próximo intento. Nada se ejecuta antes de que el checksum coincida.',
    dl_artefato: 'Artefacto oficial',
    dl_rotulo: 'Descarga',
    btn_dl_resolver: 'Obtener el artefacto oficial',
    btn_dl_cancelar: 'Cancelar descarga',
    dl_status: 'Descargando el artefacto oficial…',
    dl_cancelando:
      'Cancelando la descarga; lo que ya llegó se guarda para el próximo intento…',
    dl_interrompido: 'Descarga interrumpida.',
    dl_progresso: '{feito} de {total} ({pct}%)',
    erro_download:
      'La descarga falló: {msg}. Inténtalo de nuevo; lo que ya llegó se guarda.',
    erro_cancelar_download: 'No se pudo cancelar la descarga: {msg}.',
    dl_acao_reabrir: 'cierra la ventana y abre Garra de nuevo',
    dl_ok_verificado: 'Descarga verificada',
    dl_ok_concluido: 'Descarga completada',
    dl_retomado: 'reanudado desde el parcial',
    exe_fase_baixando: 'Descargando…',
    exe_fase_cancelado: 'Descarga cancelada — el parcial queda para reanudar',
    exe_fase_falhou: 'La descarga se detuvo — el parcial queda para reanudar',
    exe_fase_verificando: 'Verificando el archivo descargado',
    exe_falta: 'Faltan {falta}',
    exe_verificando: 'Falta comprobar la integridad del archivo',
    btn_dl_retomar: 'Reanudar descarga',

    inst_titulo: 'Instalar',
    inst_intro:
      'La instalación solo ocurre con el artefacto verificado y la firma ' +
      'comprobada; nada se ejecuta antes. Los pasos que necesitan ' +
      'administrador esperan un paso aprobado, nunca ocultos en un clic.',
    btn_inst_preparar: 'Comprobar la firma y preparar',
    inst_acao: 'Acción autenticada',
    btn_inst_executar: 'Instalar ahora',
    btn_inst_elevar: 'Elevar e instalar',
    inst_acao_rodar: 'Ejecutar {programa} {argumentos}',
    inst_acao_copiar: 'Copiar el artefacto a la carpeta del programa',
    inst_acao_montar: 'Montar la imagen con {programa} {argumentos}',
    inst_eleva:
      'Este paso necesita administrador: nada se ejecutó. Espera el paso de ' +
      'elevación aprobado.',
    inst_preparado: 'Firma comprobada. Listo para instalar.',
    inst_executando: 'Instalando…',
    inst_ok_rodado: 'Instalador ejecutado; sigue lo que muestre.',
    inst_ok_copiado: 'Instalado en {destino}.',
    inst_ok_montado: 'Imagen montada para el siguiente paso.',
    inst_elevando: 'Pidiendo elevación al sistema…',
    inst_ok_elevado: 'Elevación completada; sigue lo que muestre el instalador.',
    erro_instalar: 'No se pudo instalar: {msg}.',
    erro_elevar: 'La elevación no se completó: {msg}.',
    erro_sem_artefato: 'descarga y verifica el artefacto antes de instalar',

    canais_titulo: 'Canales',
    canais_intro:
      'El chat de la aplicación siempre funciona. Marca Telegram o WhatsApp si ' +
      'quieres conversar por allí; un canal marcado queda pendiente hasta conectar, ' +
      'y solo una conversación real aprueba este paso.',
    canais_status: 'Leyendo los canales disponibles…',
    btn_canais_resumo: 'Ver resumen de canales',
    card_etapa_canais: 'Etapa de canales',
    canal_chat_local: 'Chat de la aplicación',
    canal_telegram: 'Telegram',
    canal_whatsapp: 'WhatsApp',
    canal_det_chat: 'Siempre disponible, no necesita cuenta.',
    canal_det_telegram: 'Necesita tu propio bot en Telegram.',
    canal_det_whatsapp: 'Necesita emparejar un número.',
    est_nao_config: 'No configurado',
    est_pendente: 'Pendiente',
    est_conectado: 'Conectado, falta la conversación',
    est_aprovada: 'Conversación aprobada',
    wa_titulo: 'WhatsApp',
    wa_intro:
      'WhatsApp se empareja por un QR que aparece aquí mismo — sin instalar ' +
      'Node ni abrir terminal. Antes de emparejar, indica si el número es el ' +
      'tuyo o uno dedicado a Garra.',
    wa_numero_rotulo: 'Número de WhatsApp',
    wa_modo_rotulo: 'Este número es',
    wa_modo_escolha: 'Elige…',
    wa_modo_proprio: 'Mi propio número',
    wa_modo_dedicado: 'Un número dedicado a Garra',
    wa_sem_modo: 'Indica si el número es el tuyo o uno dedicado a Garra antes de emparejar.',
    wa_qr_expirou: 'El QR anterior expiró; este es un QR nuevo.',
    wa_qr_rotulo: 'Escanea el QR en WhatsApp',
    wa_qr_contagem: 'QR {tentativa} de {max}',
    wa_aguardando: 'Conectando a WhatsApp…',
    wa_concluido: 'WhatsApp conectado',
    wa_falhou: 'El emparejamiento falló ({codigo}). Genera un QR nuevo para reintentar.',
    wa_cancelado: 'Emparejamiento cancelado.',
    wa_parado: 'El emparejamiento se detuvo sin terminar. Inícialo de nuevo para generar un QR.',
    wa_sem_numero: 'Indica el número de WhatsApp antes de emparejar.',
    btn_wa_iniciar: 'Iniciar emparejamiento',
    btn_wa_reconectar: 'Reconectar',
    btn_wa_cancelar: 'Cancelar emparejamiento',
    erro_wa_iniciar: 'No se pudo iniciar el emparejamiento: {msg}',
    erro_wa_cancelar: 'No se pudo cancelar el emparejamiento: {msg}',
    erro_wa_estado: 'No se pudo leer el estado del emparejamiento: {msg}',
    resumo_so_chat: 'Todo listo: Garra se queda solo en el chat de la aplicación.',
    resumo_pendencia: 'Todavía falta conectar los canales marcados antes de aprobar este paso.',
    resumo_nenhum: 'Ningún canal externo elegido.',
    erro_canais_listar: 'No fue posible listar los canales: {msg}.',
    erro_canais_resumo: 'No fue posible leer el resumen de los canales: {msg}.',
    telegram_titulo: 'Bot de Telegram',
    telegram_intro:
      'Si quieres conversar mediante tu propio bot de Telegram, pega aquí el ' +
      'token que te dio BotFather. La verificación consulta al propio Telegram; ' +
      'el token no se vuelve a mostrar en pantalla.',
    telegram_rotulo_token: 'Token del bot',
    btn_telegram_verificar: 'Verificar bot',
    telegram_bot_verificado: 'Bot verificado',
    telegram_bot_confirmado_usuario: 'Bot @{usuario} confirmado.',
    telegram_bot_confirmado: 'Bot confirmado.',
    telegram_associacao_ativa: 'Asociación activa con @{usuario}.',
    telegram_associacao_recomecar: 'No se pudo leer la asociación guardada; vuelve a emparejar.',
    btn_telegram_parear: 'Emparejar en Telegram',
    btn_telegram_cancelar: 'Cancelar emparejamiento',
    telegram_pareamento_titulo: 'Emparejamiento del bot',
    telegram_pareamento_abrir: 'Abrir conversación del bot',
    telegram_pareamento_prazo: 'Vale {minutos} min; {tentativas} intento(s) restante(s).',
    telegram_pareamento_aguardando: 'Esperando el /start en el bot. Garra comprueba solo.',
    telegram_pareamento_associado: 'Bot emparejado y asociación guardada.',
    telegram_pareamento_associado_nao_gravado: 'Bot emparejado, pero la asociación no se guardó.',
    telegram_pareamento_encerrado: 'Emparejamiento terminado: {motivo} Vuelve a emparejar.',
    telegram_motivo_codigo_fraco: 'el código es demasiado corto.',
    telegram_motivo_codigo_divergente: 'el código no coincide con el enviado.',
    telegram_motivo_chat_nao_privado: 'la conversación debe ser privada.',
    telegram_motivo_remetente_bot: 'el mensaje vino de un bot.',
    telegram_motivo_ja_associado: 'este bot ya tiene dueño.',
    telegram_motivo_expirado: 'el código expiró.',
    telegram_motivo_esgotado: 'los intentos se agotaron.',
    telegram_motivo_cancelado: 'el emparejamiento fue cancelado.',
    telegram_falha_leitura_rede: 'Telegram no respondió (red); la próxima consulta sigue.',
    telegram_falha_leitura_status: 'Telegram rechazó la consulta (estado); la próxima consulta sigue.',
    telegram_falha_leitura_formato:
      'Telegram respondió en un formato inesperado; la próxima consulta sigue.',
    telegram_falha_leitura_recusado: 'Telegram rechazó la lectura; la próxima consulta sigue.',
    telegram_persistencia_falhou:
      'El emparejamiento terminó, pero no fue posible guardar la asociación; vuelve a emparejar.',
    erro_telegram_pareamento: 'No fue posible abrir el emparejamiento: {msg}.',
    erro_telegram_pulso: 'La consulta del emparejamiento falló: {msg}.',
    erro_telegram_cancelar: 'No se pudo cancelar el emparejamiento: {msg}.',
    erro_telegram_vazio: 'Introduce el token del bot antes de verificar.',
    erro_telegram: 'No fue posible verificar el token: {msg}.',
    valor_desconhecido: 'desconocida',

    provedor_titulo: 'Proveedor en línea',
    provedor_resultado_rotulo: 'Prueba del modelo',
    provedor_intro:
      'Elige quién responde y prueba el modelo de verdad: solo la respuesta ' +
      'completa del modelo elegido cuenta. Una clave guardada o el primer token no bastan.',
    provedor_servico_rotulo: 'Servicio',
    provedor_metodo_rotulo: 'Autenticación',
    provedor_modelo_rotulo: 'Modelo',
    provedor_chave_rotulo: 'Clave de API',
    btn_provedor_testar: 'Probar el modelo',
    provedor_status: 'Probando el modelo elegido…',
    provedor_ok: 'El modelo respondió',
    provedor_falhou: 'El modelo no respondió',
    provedor_etapa_credencial: 'Credencial',
    provedor_etapa_acesso: 'Acceso al modelo',
    provedor_etapa_inferencia: 'Respuesta completa',
    provedor_resposta: 'Respuesta: {texto}',
    provedor_modelo_vazio: 'Indica el modelo antes de probar.',
    provedor_chave_vazia: 'Indica la clave de API antes de probar.',
    provedor_credencial_guardada:
      'Clave guardada en el llavero del sistema. La app sigue conectada tras reiniciar.',
    provedor_credencial_erro:
      'La clave pasó la prueba, pero no se guardó: {msg}.',
    provedor_navegador_indisponivel:
      'El inicio de sesión por navegador aún no está en esta pantalla; usa la clave de API por ahora.',
    provedor_catalogo_falhou: 'No fue posible listar los proveedores: {msg}.',
    erro_provedor: 'No fue posible probar el proveedor: {msg}.',
    provedor_chatgpt: 'ChatGPT (inicio de sesión en navegador)',
    provedor_openai: 'OpenAI (API)',
    provedor_claude: 'Claude (API Anthropic)',
    provedor_openrouter: 'OpenRouter',
    metodo_chave: 'Clave de API',
    metodo_navegador: 'Inicio de sesión en navegador',

    teste_titulo: 'Prueba de conversación',
    teste_intro: 'El canal solo se aprueba con una conversación real: inicie la prueba, envíe a Garra el mensaje con el identificador y valide cuando llegue la respuesta. La pantalla no declara ni el canal ni el desenlace — ambos vienen del vínculo guardado y de la evidencia que el canal registra.',
    teste_convite_rotulo: 'Envíe este mensaje a Garra',
    teste_espera: 'Después de enviar, espere la respuesta de Garra en el mismo chat y pulse validar.',
    teste_status: 'Validando la conversación…',
    btn_teste_convidar: 'Iniciar prueba de conversación',
    btn_teste_validar: 'Validar conversación',
    teste_resultado_rotulo: 'Conversación de prueba',
    teste_ok: 'Prueba de conversación validada',
    teste_etapa_ausente: 'La capa respondió, pero la etapa de la prueba de conversación no está validada en el checkpoint; nada fue aprobado.',
    teste_erro_convidar: 'No fue posible iniciar la prueba: {msg}',
    teste_erro_validar: 'No fue posible validar la conversación: {msg}',
    nuvem_titulo: 'Garra Cloud',
    nuvem_em_breve: 'Próximamente',
    nuvem_em_breve_texto:
      'La conexión con Garra Cloud todavía no está disponible. Usa un proveedor en línea o un modelo local.',
    nuvem_intro:
      'La conexión con Garra Cloud solo vale con la cuenta, la instancia y el modelo ' +
      'autorizados. Esta pantalla muestra el estado que la aplicación conoce.',
    card_conexao: 'Conexión',
    nuvem_atualizar_texto: 'Actualiza la aplicación para hablar con la versión actual del servicio.',
    btn_nuvem_ler: 'Leer estado de la conexión',
    btn_nuvem_desconectar: 'Desconectar y cambiar de cuenta',
    btn_nuvem_conectar: 'Conectar a Garra Cloud',
    btn_nuvem_confirmar_instancia: 'Confirmar el cambio de instancia',
    erro_nuvem_confirmar: 'No fue posible confirmar el cambio de instancia: {msg}.',
    btn_nuvem_concluir: 'Completar la conexión',
    nuvem_confirmacao: 'Cuenta {conta} · instancia {instancia} · modelo(s) {modelos}',
    nuvem_prazo: 'Sesión válida por {minutos} min más.',
    btn_nuvem_renovar: 'Renovar sesión',
    nuvem_renovar_falhou: 'No fue posible renovar la sesión: {msg}.',
    erro_nuvem: 'No fue posible leer el estado de la conexión: {msg}.',
    erro_nuvem_conectar: 'No fue posible conectar a Garra Cloud: {msg}',
    nuvem_desconectado: 'Sin conexión',
    nuvem_aguardando_navegador: 'Esperando el navegador',
    nuvem_aguardando_conta: 'Esperando confirmación de la cuenta',
    nuvem_conectada: 'Conectado',
    nuvem_expirado: 'Conexión expirada',
    nuvem_cancelada: 'Conexión cancelada',
    nuvem_indisponivel: 'Servicio no disponible',
    nuvem_contrato: 'Actualización necesaria',
    nuvem_conta_diferente: 'Otra cuenta conectada',
    nuvem_outra_instancia: 'Cuenta en otra instancia',
    nuvem_logout_nao_persistido: 'Cierre de sesión solo en esta app',
    nuvem_conectada_nao_persistida: 'Conectado, pero no guardado',
    nuvem_desconhecido: 'Estado desconocido',
    nuvem_link_rotulo: 'Enlace de conexión (ábrelo en el navegador)',
    credenciais_titulo: 'Credencial protegida',
    credenciais_intro:
      'La credencial de Garra Cloud vive en el llavero del sistema, nunca en ' +
      'texto abierto. Esta pantalla muestra el estado que la app puede leer ahora.',
    card_credencial: 'Credencial',
    btn_credenciais_ler: 'Leer estado de la credencial',
    erro_credenciais: 'No se pudo leer el estado de la credencial: {msg}.',
    credenciais_coletar_aviso:
      'Ingresar una credencial nueva todavía se hace en Garra; esta pantalla solo lee el estado.',
    cred_cofre_bloqueado: 'Llavero bloqueado',
    cred_cofre_ausente: 'Sin llavero en el sistema',
    cred_cofre_sem_permissao: 'Sin permiso en el llavero',
    cred_cofre_sessao_usuario: 'Sesión del usuario',
    cred_credencial_configurada: 'Credencial guardada',
    cred_credencial_expirada: 'Credencial vencida',
    cred_credencial_nao_configurada: 'Sin credencial',
    cred_credencial_ilegivel: 'Credencial ilegible',
    cred_credencial_restauravel: 'Copia confirmada',
    btn_credenciais_restaurar: 'Restaurar desde la copia',
    erro_credenciais_restauracao: 'No se pudo restaurar la copia confirmada: {msg}.',
    cred_desconhecido: 'Estado desconocido',
    credenciais_senha_rotulo: 'Contraseña del cofre cifrado',
    credenciais_senha_ajuda:
      'La contraseña abre el cofre solo en este equipo. No se guarda ni se envía a ningún lugar.',
    btn_credenciais_desbloquear: 'Desbloquear cofre',
    btn_credenciais_desbloquear_so: 'Desbloquear en el sistema',
    cred_desbloqueio_so_nao_concluido:
      'El sistema no completó el desbloqueo: el cofre sigue cerrado. Inténtalo de nuevo o abre el llavero del sistema.',
    erro_credenciais_desbloqueio: 'No se pudo desbloquear el cofre: {msg}.',
    cred_senha_incorreta: 'Contraseña incorrecta. El cofre sigue bloqueado e intacto.',
    cred_senha_diretorio_invalido:
      'No se pudo restringir al dueño el directorio del cofre. No se cambió nada.',
    cred_senha_arquivo_ilegivel: 'No se pudo leer el archivo del cofre. No se cambió nada.',
    cred_senha_nao_se_aplica: 'Este sistema usa el llavero del SO; la contraseña del cofre propio no aplica.',
    cred_senha_invalida: 'La contraseña debe ser texto.',
    cred_senha_vazia: 'Escriba la contraseña del cofre.',
    cred_migracao_rotulo: 'Configuración anterior',
    cred_migracao_importadas: '{n} clave(s) de proveedor importada(s) del config.yml anterior',
    cred_migracao_ja_presentes: 'Ya estaban en el cofre: {nomes}',
    cred_migracao_config_alheia:
      'El config.yml de esta carpeta pertenece a otra instalación de Garra ({versao}); no se importó ni se cambió nada.',
    btn_credenciais_migrar: 'Importar de nuevo',
    erro_credenciais_migracao:
      'No se pudo importar la configuración anterior: {msg}. Si el cofre está ' +
      'bloqueado, desbloquéelo y vuelva a intentarlo.',

    dirs_titulo: 'Directorios',
    dirs_intro:
      'Programa, datos y modelos son tres directorios distintos. En paquete nativo, ' +
      'las rutas de programa y datos son del gestor; los modelos siguen siendo suyos.',
    btn_dirs_ver: 'Ver directorios',
    btn_dirs_salvar: 'Guardar directorios',
    dirs_papel_programa: 'directorio del programa',
    dirs_papel_dados: 'directorio de datos y configuración',
    dirs_papel_modelos: 'directorio de los modelos',
    dirs_fixacao_livre: 'elegido por usted en esta pantalla',
    dirs_fixacao_gerenciador: 'ruta del gestor de paquetes ({gerenciador}) — la actualización es suya',
    dirs_fixacao_indefinida: 'origen desconocido: no se prometerá nada',
    dirs_fixacao_desconhecida: 'fijación no informada por la aplicación',
    dirs_definir: 'programa, datos y modelos son tres directorios separados',
    dirs_ok: 'directorios verificados: programa, datos y modelos separados',
    dirs_status_corrigir: 'corrija los directorios antes de continuar',
    dirs_informar_origem: 'indique de dónde viene la instalación antes de elegir directorios',
    dirs_sem_escolhas: 'el Setup aún no tiene elecciones guardadas',
    dirs_corrigir: 'los directorios no fueron aceptados: {motivo}.',
    dirs_motivo_vazio: 'todo directorio necesita una ruta',
    dirs_motivo_relativo: 'la ruta debe ser absoluta',
    dirs_motivo_nao_normalizado: 'la ruta tiene un tramo de navegación (..)',
    dirs_motivo_iguais: 'las rutas no pueden ser iguales',
    dirs_motivo_sobreposto: 'un directorio no puede contener a otro',
    dirs_motivo_desconhecido: 'motivo no informado por la aplicación',
    erro_dirs: 'no fue posible leer los directorios: {msg}.',
    erro_dirs_salvar: 'no fue posible guardar los directorios: {msg}.',
  };

  const FR = {
    marca: 'Garra · Setup',
    retomada_titulo: 'Reprendre l’installation interrompue',
    retomada_retomar_de: 'Reprendre à partir de : {etapa}',
    retomada_estado_validado: 'validée',
    retomada_estado_aguardando_acao: 'en attente d’action',
    retomada_estado_em_andamento: 'en cours',
    retomada_estado_falhou: 'a échoué',
    retomada_estado_cancelado: 'annulée',
    idioma_rotulo: 'Langue',
    erro_sem_ponte: 'interface sans la passerelle de l’application',
    etapa_idioma: 'Langue',
    etapa_destino: 'Destination',
    etapa_preparacao: 'Préparation',
    etapa_inteligencia: 'Intelligence',
    etapa_identidade: 'Identité',
    etapa_canal: 'Canal',
    etapa_teste: 'Test de conversation',

    verificar_titulo: 'Vérifier mon ordinateur',
    verificar_intro:
      'Nous allons lire la mémoire, la carte graphique et l’espace disque libre de cet ' +
      'ordinateur et indiquer quel modèle local y tient. Rien n’est téléchargé à cette étape.',
    verificar_status: 'Analyse de l’ordinateur…',
    card_proc: 'Processeur',
    card_gpu: 'Carte graphique',
    card_disco: 'Disque libre',
    card_mem: 'Mémoire pour le modèle',
    card_modelo: 'Modèle suggéré',
    btn_verificar: 'Vérifier mon ordinateur',
    btn_verificar_novo: 'Vérifier à nouveau',
    erro_verificar:
      'Impossible de vérifier cet ordinateur : {msg}. Réessayez ; si le problème persiste, ' +
      'lancez Garra en ligne de commande.',

    cap_ok: 'OK',
    cap_ausente: 'Introuvable',
    cap_insuficiente: 'Insuffisant',
    cap_desconhecida: 'Impossible de mesurer',
    nivel_recomendado: 'Recommandé',
    nivel_possivel: 'Possible, avec peu de marge',
    nivel_insuficiente: 'Ne tient pas sur cet ordinateur',
    nivel_desconhecido: 'Impossible de conclure',
    mem_detalhe_ok: 'limite utilisée pour choisir le modèle',
    mem_detalhe_ausente: 'mémoire non signalée par la sonde',
    rec_nenhum: 'Aucun modèle du catalogue ne tient sur cet ordinateur.',
    rec_nenhum_detalhe: 'Les dimensions ci-dessus en expliquent la raison.',
    rec_detalhe_baixar: 'à télécharger',
    rec_detalhe_contexto: 'jetons de contexte',

    atualizar_titulo: 'Mettre à jour Garra',
    atualizar_intro:
      'Si Garra est déjà installé, cette étape lit ce que l’installation précédente ' +
      'a laissé prêt — sans redemander langue, destination ni nom. Rien n’est modifié ici.',
    preparar_status: 'Lecture de ce que l’installation précédente a laissé prêt…',
    card_herdadas: 'Déjà hérité de l’installation précédente',
    card_mudou: 'A changé depuis la dernière fois',
    btn_preparar: 'Préparer la mise à jour',
    preparo_resumo_ok: 'Prêt : la mise à jour ne redemandera pas {itens}.',
    preparo_resumo_nada: 'La mise à jour était déjà préparée ; rien n’a changé depuis la dernière lecture.',

    plano_titulo: 'Plan avant le téléchargement',
    plano_intro:
      'Le plan montre chaque étape, le téléchargement et l’espace disque — y ' +
      'compris la copie de sauvegarde lors d’une mise à jour — avant tout octet.',
    btn_plano: 'Vérifier le plan',
    plano_status: 'Préparation du plan d’installation…',
    plano_passos: 'Étapes dans l’ordre',
    plano_totais: 'Téléchargement et disque',
    plano_estimado:
      'Le coût installé est une estimation haute : le manifeste ne publie que ' +
      'la taille compressée du fichier.',
    plano_espaco: 'Espace disque',
    plano_falta_rotulo: 'Espace insuffisant',
    plano_cabe: 'Tient : {disponivel} libres à la destination.',
    plano_nao_cabe: 'Ne tient pas dans les {disponivel} libres de la destination.',
    plano_falta_texto: 'Il manque {falta}. Libérez cet espace avant de télécharger.',
    plano_totais_texto:
      'Téléchargement {download} ; disque {disco} ; pic avec sauvegarde {pico}.',
    plano_passo_custo: 'téléchargement {download}, disque {disco}',
    plano_passo_eleva: 'demande un administrateur',
    plano_passo_destrutivo: 'supprime l’existant',
    erro_plano:
      'Impossible de construire le plan : {msg}. Rien n’a été téléchargé ; ' +
      'vérifiez la destination et réessayez.',
    passo_remover_anterior: 'Supprimer l’installation précédente',
    passo_baixar: 'Télécharger l’artefact officiel',
    passo_verificar_artefato: 'Vérifier le checksum et la signature',
    passo_instalar_pacote_nativo: 'Installer le paquet natif',
    passo_substituir_binario: 'Copier le binaire vers la destination',
    passo_criar_atalho: 'Créer le raccourci',
    deps_titulo: 'Dépendances du paquet',
    deps_intro:
      'Le paquet natif a besoin de bibliothèques système. Cette étape mesure ce ' +
      'qui manque pour le format publié par la release — et affiche seulement la ' +
      'commande ; c\'est vous qui l\'exécutez dans le terminal.',
    btn_deps: 'Vérifier les dépendances',
    deps_status: 'Mesure des dépendances système…',
    deps_estado_rotulo: 'État de la préparation',
    deps_estado_completo: 'Tout est prêt pour ce format',
    deps_estado_bloqueado: 'Des paquets système manquent',
    deps_estado_nao_medido: 'Impossible de mesurer ce système',
    deps_estado_nao_se_aplica: 'Ce paquet n\'utilise pas la préparation des dépendances',
    deps_nao_se_aplica:
      'L\'artefact de cette plateforme n\'est ni .deb, ni .rpm, ni AppImage : ' +
      'il n\'y a donc aucune dépendance de gestionnaire à mesurer. Rien à ' +
      'installer ici.',
    deps_faltando_rotulo: 'Manque pour ce format',
    deps_opcionais_rotulo: 'Optionnels : dégradent une fonction, ne bloquent pas',
    deps_comando_rotulo: 'Commande à exécuter vous-même',
    deps_comando_aviso:
      'Cet écran n\'exécute pas la commande : installer un paquet système ' +
      'demande les droits d\'administrateur, et cette décision vous revient.',
    deps_alternativa_rotulo: 'Alternative sans installer de paquet',
    deps_resumo_completo: 'Rien ne manque : les dépendances obligatoires sont présentes.',
    deps_resumo_completo_opcionais:
      'Rien ne bloque l\'installation. Optionnels absents : {itens}.',
    deps_resumo_bloqueado:
      '{quantos} paquet(s) manquant(s) : {itens}. Exécutez la commande ci-dessus ' +
      'et vérifiez de nouveau.',
    deps_resumo_nao_medido:
      'Les paquets de ce système n\'ont pas pu être lus ; cela ne signifie pas ' +
      'qu\'il en manque. Vérifiez avec le gestionnaire de votre distribution ' +
      'avant d\'installer.',
    deps_resumo_desconhecido: 'État non reconnu par l\'écran : {estado}',
    deps_motivo_gerenciador_nao_identificado:
      'Le gestionnaire de paquets de cette distribution n\'a pas été identifié.',
    deps_motivo_listagem_falhou: 'La lecture des paquets installés n\'a pas abouti.',
    deps_motivo_listagem_vazia: 'Le gestionnaire a répondu sans liste de paquets.',
    deps_motivo_outro: 'Motif transmis par l\'application : {codigo}',
    erro_deps:
      'Impossible de vérifier les dépendances : {msg}. Rien n\'a été installé ; ' +
      'réessayez.',
    erro_preparar:
      'Impossible de préparer la mise à jour : {msg}. Réessayez ; si le problème persiste, ' +
      'utilisez Garra en ligne de commande.',
    div_versao: 'L’installation enregistrée est {registrada} et celle trouvée maintenant est {encontrada}.',
    div_destino: 'Le dossier du programme n’est plus sur le disque.',
    div_config: 'La configuration n’a pas été trouvée à la destination.',
    div_processo: 'Garra est déjà en cours d’exécution : fermez-le avant de mettre à jour.',
    div_credencial_perdida: 'La clé du fournisseur n’est plus dans le coffre (état : {estado}). Reconfigurez-la.',
    div_credencial_bloqueada: 'Le coffre est verrouillé : déverrouillez-le pour réutiliser la clé enregistrée.',
    div_cofre_ilegivel: 'Le coffre a refusé la lecture de la clé : vérifiez les permissions du trousseau et réessayez.',
    div_reinicio: 'L’ordinateur a redémarré depuis la dernière étape.{modo} La clé est toujours dans le coffre ; s’il est verrouillé, déverrouillez-le pour continuer.',
    div_reinicio_servico: ' Garra a démarré comme service système : le coffre de l’utilisateur peut arriver verrouillé.',
    div_outro: 'Changement non reconnu : {tipo}',

    dl_titulo: 'Télécharger et installer',
    dl_intro:
      'Le téléchargement peut être repris et annulé ; ce qui est déjà arrivé est ' +
      'conservé pour la prochaine tentative. Rien ne s’exécute avant la vérification du checksum.',
    dl_artefato: 'Artefact officiel',
    dl_rotulo: 'Téléchargement',
    btn_dl_resolver: 'Obtenir l’artefact officiel',
    btn_dl_cancelar: 'Annuler le téléchargement',
    dl_status: 'Téléchargement de l’artefact officiel…',
    dl_cancelando:
      'Annulation du téléchargement ; ce qui est déjà arrivé est conservé pour la prochaine tentative…',
    dl_interrompido: 'Téléchargement interrompu.',
    dl_progresso: '{feito} sur {total} ({pct} %)',
    erro_download:
      'Le téléchargement a échoué : {msg}. Réessayez ; ce qui est déjà arrivé est conservé.',
    erro_cancelar_download: 'Le téléchargement n’a pas pu être annulé : {msg}.',
    dl_acao_reabrir: 'fermez la fenêtre et rouvrez Garra',
    dl_ok_verificado: 'Téléchargement vérifié',
    dl_ok_concluido: 'Téléchargement terminé',
    dl_retomado: 'repris depuis le fichier partiel',
    exe_fase_baixando: 'Téléchargement…',
    exe_fase_cancelado: 'Téléchargement annulé — le partiel reste pour reprendre',
    exe_fase_falhou: "Le téléchargement s'est arrêté — le partiel reste pour reprendre",
    exe_fase_verificando: 'Vérification du fichier téléchargé',
    exe_falta: 'Il reste {falta}',
    exe_verificando: "L'intégrité du fichier reste à vérifier",
    btn_dl_retomar: 'Reprendre le téléchargement',

    inst_titulo: 'Installer',
    inst_intro:
      "L'installation n'a lieu qu'avec l'artefact vérifié et la signature " +
      'contrôlée ; rien ne s’exécute avant. Les étapes qui demandent un ' +
      'administrateur attendent une étape approuvée, jamais cachées dans un clic.',
    btn_inst_preparar: 'Vérifier la signature et préparer',
    inst_acao: 'Action authentifiée',
    btn_inst_executar: 'Installer maintenant',
    btn_inst_elevar: 'Élever et installer',
    inst_acao_rodar: 'Exécuter {programa} {argumentos}',
    inst_acao_copiar: "Copier l'artefact dans le dossier du programme",
    inst_acao_montar: "Monter l'image avec {programa} {argumentos}",
    inst_eleva:
      'Cette étape demande un administrateur : rien n’a été exécuté. Elle ' +
      "attend l'étape d'élévation approuvée.",
    inst_preparado: 'Signature vérifiée. Prêt à installer.',
    inst_executando: 'Installation…',
    inst_ok_rodado: "Programme d'installation exécuté ; suivez ce qu'il affiche.",
    inst_ok_copiado: 'Installé dans {destino}.',
    inst_ok_montado: "Image montée pour l'étape suivante.",
    inst_elevando: "Demande d'élévation au système…",
    inst_ok_elevado: "Élévation terminée ; suivez ce qu'affiche le programme d'installation.",
    erro_instalar: "Impossible d'installer : {msg}.",
    erro_elevar: "L'élévation n'a pas abouti : {msg}.",
    erro_sem_artefato: "téléchargez et vérifiez l'artefact avant d'installer",

    canais_titulo: 'Canaux',
    canais_intro:
      'Le chat de l’application fonctionne toujours. Cochez Telegram ou WhatsApp si ' +
      'vous voulez discuter là-bas ; un canal coché reste en attente jusqu’à la connexion, ' +
      'et seule une vraie conversation valide cette étape.',
    canais_status: 'Lecture des canaux disponibles…',
    btn_canais_resumo: 'Voir le résumé des canaux',
    card_etapa_canais: 'Étape des canaux',
    canal_chat_local: 'Chat de l’application',
    canal_telegram: 'Telegram',
    canal_whatsapp: 'WhatsApp',
    canal_det_chat: 'Toujours disponible, aucun compte requis.',
    canal_det_telegram: 'Nécessite votre propre bot sur Telegram.',
    canal_det_whatsapp: 'Nécessite l’appairage d’un numéro.',
    est_nao_config: 'Non configuré',
    est_pendente: 'En attente',
    est_conectado: 'Connecté, conversation manquante',
    est_aprovada: 'Conversation approuvée',
    wa_titulo: 'WhatsApp',
    wa_intro:
      'WhatsApp s’appaire via un QR affiché ici même — sans installer Node ni ' +
      'ouvrir un terminal. Avant d’appairer, indiquez si le numéro est le ' +
      'vôtre ou un numéro dédié à Garra.',
    wa_numero_rotulo: 'Numéro WhatsApp',
    wa_modo_rotulo: 'Ce numéro est',
    wa_modo_escolha: 'Choisissez…',
    wa_modo_proprio: 'Mon propre numéro',
    wa_modo_dedicado: 'Un numéro dédié à Garra',
    wa_sem_modo: 'Indiquez si le numéro est le vôtre ou un numéro dédié à Garra avant d’appairer.',
    wa_qr_expirou: 'Le QR précédent a expiré ; celui-ci est nouveau.',
    wa_qr_rotulo: 'Scannez le QR dans WhatsApp',
    wa_qr_contagem: 'QR {tentativa} sur {max}',
    wa_aguardando: 'Connexion à WhatsApp…',
    wa_concluido: 'WhatsApp connecté',
    wa_falhou: 'L’appairage a échoué ({codigo}). Générez un nouveau QR pour réessayer.',
    wa_cancelado: 'Appairage annulé.',
    wa_parado: 'L’appairage s’est arrêté sans aboutir. Relancez-le pour générer un QR.',
    wa_sem_numero: 'Indiquez le numéro WhatsApp avant d’appairer.',
    btn_wa_iniciar: 'Démarrer l’appairage',
    btn_wa_reconectar: 'Reconnecter',
    btn_wa_cancelar: 'Annuler l’appairage',
    erro_wa_iniciar: 'Impossible de démarrer l’appairage : {msg}',
    erro_wa_cancelar: 'Impossible d’annuler l’appairage : {msg}',
    erro_wa_estado: 'Impossible de lire l’état de l’appairage : {msg}',
    resumo_so_chat: 'Tout est prêt : Garra reste dans le chat de l’application.',
    resumo_pendencia: 'Il reste à connecter les canaux cochés avant de valider cette étape.',
    resumo_nenhum: 'Aucun canal externe choisi.',
    erro_canais_listar: 'Impossible de lister les canaux : {msg}.',
    erro_canais_resumo: 'Impossible de lire le résumé des canaux : {msg}.',
    telegram_titulo: 'Bot Telegram',
    telegram_intro:
      'Pour discuter via votre propre bot Telegram, collez ici le jeton fourni ' +
      'par BotFather. La vérification interroge Telegram lui-même ; le jeton ' +
      'n’est jamais réaffiché à l’écran.',
    telegram_rotulo_token: 'Jeton du bot',
    btn_telegram_verificar: 'Vérifier le bot',
    telegram_bot_verificado: 'Bot vérifié',
    telegram_bot_confirmado_usuario: 'Bot @{usuario} confirmé.',
    telegram_bot_confirmado: 'Bot confirmé.',
    telegram_associacao_ativa: 'Association active avec @{usuario}.',
    btn_telegram_parear: 'Appairer sur Telegram',
    btn_telegram_cancelar: 'Annuler l’appairage',
    telegram_pareamento_titulo: 'Appairage du bot',
    telegram_pareamento_abrir: 'Ouvrir la conversation du bot',
    telegram_pareamento_prazo: 'Valable {minutos} min ; {tentativas} tentative(s) restante(s).',
    telegram_pareamento_aguardando: 'En attente du /start dans le bot. Garra vérifie seul.',
    telegram_pareamento_associado: 'Bot appairé et association enregistrée.',
    telegram_pareamento_associado_nao_gravado:
      'Bot appairé, mais l’association n’a pas été enregistrée.',
    telegram_pareamento_encerrado: 'Appairage terminé : {motivo} Refaites l’appairage.',
    telegram_motivo_codigo_fraco: 'le code est trop court.',
    telegram_motivo_codigo_divergente: 'le code ne correspond pas à celui envoyé.',
    telegram_motivo_chat_nao_privado: 'la conversation doit être privée.',
    telegram_motivo_remetente_bot: 'le message vient d’un bot.',
    telegram_motivo_ja_associado: 'ce bot a déjà un propriétaire.',
    telegram_motivo_expirado: 'le code a expiré.',
    telegram_motivo_esgotado: 'les tentatives sont épuisées.',
    telegram_motivo_cancelado: 'l’appairage a été annulé.',
    telegram_falha_leitura_rede:
      'Telegram n’a pas répondu (réseau) ; la vérification suivante continue.',
    telegram_falha_leitura_status:
      'Telegram a refusé la vérification (statut) ; la vérification suivante continue.',
    telegram_falha_leitura_formato:
      'Telegram a répondu dans un format inattendu ; la vérification suivante continue.',
    telegram_falha_leitura_recusado:
      'Telegram a refusé la lecture ; la vérification suivante continue.',
    telegram_persistencia_falhou:
      'L’appairage est terminé, mais l’association n’a pas pu être enregistrée ; refaites l’appairage.',
    erro_telegram_pareamento: 'Impossible d’ouvrir l’appairage : {msg}.',
    erro_telegram_pulso: 'La vérification de l’appairage a échoué : {msg}.',
    erro_telegram_cancelar: 'Impossible d’annuler l’appairage : {msg}.',
    telegram_associacao_recomecar: 'L\'association enregistrée n\'a pas pu être lue ; refaites l\'appairage.',
    erro_telegram_vazio: 'Saisissez le jeton du bot avant de vérifier.',
    erro_telegram: 'Impossible de vérifier le jeton : {msg}.',
    valor_desconhecido: 'inconnue',

    provedor_titulo: 'Fournisseur en ligne',
    provedor_resultado_rotulo: 'Test du modèle',
    provedor_intro:
      'Choisissez qui répond et testez le vrai modèle : seule la réponse complète ' +
      'du modèle choisi compte. Une clé enregistrée ou le premier jeton ne suffisent pas.',
    provedor_servico_rotulo: 'Service',
    provedor_metodo_rotulo: 'Authentification',
    provedor_modelo_rotulo: 'Modèle',
    provedor_chave_rotulo: 'Clé d’API',
    btn_provedor_testar: 'Tester le modèle',
    provedor_status: 'Test du modèle choisi…',
    provedor_ok: 'Le modèle a répondu',
    provedor_falhou: 'Le modèle n’a pas répondu',
    provedor_etapa_credencial: 'Identifiant',
    provedor_etapa_acesso: 'Accès au modèle',
    provedor_etapa_inferencia: 'Réponse complète',
    provedor_resposta: 'Réponse : {texto}',
    provedor_modelo_vazio: 'Indiquez le modèle avant de tester.',
    provedor_chave_vazia: 'Indiquez la clé d’API avant de tester.',
    provedor_credencial_guardada:
      'Clé enregistrée dans le trousseau du système. L’app reste connectée après un redémarrage.',
    provedor_credencial_erro:
      'La clé a réussi le test mais n’a pas été enregistrée : {msg}.',
    provedor_navegador_indisponivel:
      'La connexion par navigateur n’est pas encore sur cet écran ; utilisez la clé d’API pour l’instant.',
    provedor_catalogo_falhou: 'Impossible de lister les fournisseurs : {msg}.',
    erro_provedor: 'Impossible de tester le fournisseur : {msg}.',
    provedor_chatgpt: 'ChatGPT (connexion par navigateur)',
    provedor_openai: 'OpenAI (API)',
    provedor_claude: 'Claude (API Anthropic)',
    provedor_openrouter: 'OpenRouter',
    metodo_chave: 'Clé d’API',
    metodo_navegador: 'Connexion par navigateur',

    teste_titulo: 'Test de conversation',
    teste_intro: 'Un canal n’est approuvé que par une vraie conversation : lancez le test, envoyez à Garra le message avec l’identifiant et validez dès que la réponse arrive. L’écran ne déclare ni le canal ni l’issue — les deux viennent du lien enregistré et de la preuve que le canal consigne.',
    teste_convite_rotulo: 'Envoyez ce message à Garra',
    teste_espera: 'Après l’envoi, attendez la réponse de Garra dans le même chat puis cliquez sur valider.',
    teste_status: 'Validation de la conversation…',
    btn_teste_convidar: 'Lancer le test de conversation',
    btn_teste_validar: 'Valider la conversation',
    teste_resultado_rotulo: 'Conversation de test',
    teste_ok: 'Test de conversation validé',
    teste_etapa_ausente: 'La coque a répondu, mais l’étape du test de conversation n’est pas validée dans le checkpoint ; rien n’a été approuvé.',
    teste_erro_convidar: 'Impossible de lancer le test : {msg}',
    teste_erro_validar: 'Impossible de valider la conversation : {msg}',
    nuvem_titulo: 'Garra Cloud',
    nuvem_em_breve: 'Bientôt disponible',
    nuvem_em_breve_texto:
      'La connexion à Garra Cloud n’est pas encore disponible. Utilisez un fournisseur en ligne ou un modèle local.',
    nuvem_intro:
      'La connexion à Garra Cloud n’est valable qu’avec le compte, l’instance et le modèle ' +
      'autorisés. Cet écran montre l’état que l’application connaît.',
    card_conexao: 'Connexion',
    nuvem_atualizar_texto: 'Mettez l’application à jour pour parler à la version actuelle du service.',
    btn_nuvem_ler: 'Lire l’état de la connexion',
    btn_nuvem_desconectar: 'Se déconnecter et changer de compte',
    btn_nuvem_conectar: 'Se connecter à Garra Cloud',
    btn_nuvem_confirmar_instancia: 'Confirmer le changement d’instance',
    erro_nuvem_confirmar: 'Impossible de confirmer le changement d’instance : {msg}.',
    btn_nuvem_concluir: 'Terminer la connexion',
    nuvem_confirmacao: 'Compte {conta} · instance {instancia} · modèle(s) {modelos}',
    nuvem_prazo: 'Session valable encore {minutos} min.',
    btn_nuvem_renovar: 'Renouveler la session',
    nuvem_renovar_falhou: 'Impossible de renouveler la session : {msg}.',
    erro_nuvem: 'Impossible de lire l’état de la connexion : {msg}.',
    erro_nuvem_conectar: 'Impossible de se connecter à Garra Cloud : {msg}',
    nuvem_desconectado: 'Sans connexion',
    nuvem_aguardando_navegador: 'En attente du navigateur',
    nuvem_aguardando_conta: 'En attente de confirmation du compte',
    nuvem_conectada: 'Connecté',
    nuvem_expirado: 'Connexion expirée',
    nuvem_cancelada: 'Connexion annulée',
    nuvem_indisponivel: 'Service indisponible',
    nuvem_contrato: 'Mise à jour requise',
    nuvem_conta_diferente: 'Autre compte connecté',
    nuvem_outra_instancia: 'Compte sur une autre instance',
    nuvem_logout_nao_persistido: 'Déconnexion dans cette app seulement',
    nuvem_conectada_nao_persistida: 'Connecté, mais non enregistré',
    nuvem_desconhecido: 'État inconnu',
    nuvem_link_rotulo: 'Lien de connexion (à ouvrir dans le navigateur)',
    credenciais_titulo: 'Credential protégé',
    credenciais_intro:
      'Le credential Garra Cloud réside dans le coffre du système, jamais en ' +
      'texte clair. Cet écran montre l’état que l’application peut lire maintenant.',
    card_credencial: 'Credential',
    btn_credenciais_ler: 'Lire l’état du credential',
    erro_credenciais: 'Impossible de lire l’état du credential : {msg}.',
    credenciais_coletar_aviso:
      'Saisir un nouveau credential se fait encore dans Garra ; cet écran ne fait que lire l’état.',
    cred_cofre_bloqueado: 'Coffre verrouillé',
    cred_cofre_ausente: 'Aucun coffre sur ce système',
    cred_cofre_sem_permissao: 'Pas de permission sur le coffre',
    cred_cofre_sessao_usuario: 'Session utilisateur',
    cred_credencial_configurada: 'Credential enregistré',
    cred_credencial_expirada: 'Credential expiré',
    cred_credencial_nao_configurada: 'Aucun credential',
    cred_credencial_ilegivel: 'Credential illisible',
    cred_credencial_restauravel: 'Copie confirmée',
    btn_credenciais_restaurar: 'Restaurer depuis la sauvegarde',
    erro_credenciais_restauracao: 'Impossible de restaurer la copie confirmée : {msg}.',
    cred_desconhecido: 'État inconnu',
    credenciais_senha_rotulo: 'Phrase secrète du coffre chiffré',
    credenciais_senha_ajuda:
      'La phrase secrète ouvre le coffre uniquement sur cet ordinateur. Elle n’est ni enregistrée ni envoyée.',
    btn_credenciais_desbloquear: 'Déverrouiller le coffre',
    btn_credenciais_desbloquear_so: 'Déverrouiller dans le système',
    cred_desbloqueio_so_nao_concluido:
      'Le système n’a pas terminé le déverrouillage : le coffre reste verrouillé. Réessayez ou ouvrez le trousseau du système.',
    erro_credenciais_desbloqueio: 'Impossible de déverrouiller le coffre : {msg}.',
    cred_senha_incorreta: 'Phrase secrète incorrecte. Le coffre reste verrouillé et intact.',
    cred_senha_diretorio_invalido:
      'Le dossier du coffre n’a pas pu être réservé à son propriétaire. Rien n’a été modifié.',
    cred_senha_arquivo_ilegivel: 'Le fichier du coffre n’a pas pu être lu. Rien n’a été modifié.',
    cred_senha_nao_se_aplica: 'Ce système utilise le trousseau du système ; la phrase du coffre propre ne s’applique pas.',
    cred_senha_invalida: 'La phrase secrète doit être du texte.',
    cred_senha_vazia: 'Saisissez la phrase secrète du coffre.',
    cred_migracao_rotulo: 'Configuration précédente',
    cred_migracao_importadas: '{n} clé(s) de fournisseur importée(s) du config.yml précédent',
    cred_migracao_ja_presentes: 'Déjà dans le coffre : {nomes}',
    cred_migracao_config_alheia:
      "Le config.yml de ce dossier appartient à une autre installation de Garra ({versao}) ; rien n'a été importé ni modifié.",
    btn_credenciais_migrar: 'Importer à nouveau',
    erro_credenciais_migracao:
      'Impossible d’importer la configuration précédente : {msg}. Si le coffre est ' +
      'verrouillé, déverrouillez-le et réessayez.',

    dirs_titulo: 'Dossiers',
    dirs_intro:
      'Programme, données et modèles sont trois dossiers distincts. En paquet natif, ' +
      'les chemins du programme et des données appartiennent au gestionnaire ; les modèles restent les vôtres.',
    btn_dirs_ver: 'Voir les dossiers',
    btn_dirs_salvar: 'Enregistrer les dossiers',
    dirs_papel_programa: 'dossier du programme',
    dirs_papel_dados: 'dossier des données et de la configuration',
    dirs_papel_modelos: 'dossier des modèles',
    dirs_fixacao_livre: 'choisi par vous sur cet écran',
    dirs_fixacao_gerenciador: 'chemin du gestionnaire de paquets ({gerenciador}) — la mise à jour lui revient',
    dirs_fixacao_indefinida: 'origine inconnue : rien ne sera promis',
    dirs_fixacao_desconhecida: 'fixation non signalée par l’application',
    dirs_definir: 'programme, données et modèles sont trois dossiers séparés',
    dirs_ok: 'dossiers vérifiés : programme, données et modèles séparés',
    dirs_status_corrigir: 'corrigez les dossiers avant de continuer',
    dirs_informar_origem: 'indiquez d’où vient l’installation avant de choisir les dossiers',
    dirs_sem_escolhas: 'le Setup n’a pas encore d’options enregistrées',
    dirs_corrigir: 'les dossiers n’ont pas été acceptés : {motivo}.',
    dirs_motivo_vazio: 'chaque dossier a besoin d’un chemin',
    dirs_motivo_relativo: 'le chemin doit être absolu',
    dirs_motivo_nao_normalizado: 'le chemin contient un segment de navigation (..)',
    dirs_motivo_iguais: 'les chemins ne peuvent pas être identiques',
    dirs_motivo_sobreposto: 'un dossier ne peut pas en contenir un autre',
    dirs_motivo_desconhecido: 'motif non signalé par l’application',
    erro_dirs: 'impossible de lire les dossiers : {msg}.',
    erro_dirs_salvar: 'impossible d’enregistrer les dossiers : {msg}.',
  };

  const TEXTOS = { pt_br: PT_BR, en: EN, es: ES, fr: FR };
  const LANG_HTML = { pt_br: 'pt-BR', en: 'en', es: 'es', fr: 'fr' };
  const IDIOMAS = ['pt_br', 'en', 'es', 'fr'];

  let atual = 'pt_br';
  const ouvintes = [];

  /** Texto da chave no idioma atual; cai no PT-BR e avisa no console. */
  function t(chave, valores) {
    let bruto = (TEXTOS[atual] || PT_BR)[chave];
    if (bruto === undefined) {
      // Chave ausente num idioma e bug de release, nunca texto vazio na tela.
      console.error('idioma.js: chave ausente em ' + atual + ': ' + chave);
      bruto = PT_BR[chave] !== undefined ? PT_BR[chave] : '';
    }
    if (!valores) return bruto;
    return bruto.replace(/\{([a-z_]+)\}/g, function (_, nome) {
      return valores[nome] === undefined ? '{' + nome + '}' : String(valores[nome]);
    });
  }

  /** Pinta os elementos estáticos marcados com data-i18n. */
  function aplicarRaiz(raiz) {
    const doc = raiz || document;
    doc.querySelectorAll('[data-i18n]').forEach(function (el) {
      el.textContent = t(el.getAttribute('data-i18n'));
    });
    doc.querySelectorAll('[data-i18n-title]').forEach(function (el) {
      el.setAttribute('title', t(el.getAttribute('data-i18n-title')));
    });
    if (doc.documentElement) doc.documentElement.lang = LANG_HTML[atual] || 'pt-BR';
  }

  /** Troca o idioma e repinta; os ouvintes redesenham o dinamico. */
  function definir(idioma, raiz) {
    if (!TEXTOS[idioma]) idioma = 'pt_br';
    atual = idioma;
    aplicarRaiz(raiz);
    for (const ouvinte of ouvintes) {
      try {
        ouvinte(atual);
      } catch (erro) {
        console.error('idioma.js: ouvinte falhou', erro);
      }
    }
  }

  window.GarraIdioma = {
    t: t,
    atual: function () {
      return atual;
    },
    idiomas: IDIOMAS.slice(),
    /** Chaves de um idioma — a paridade entre idiomas e travada por teste. */
    chaves: function (idioma) {
      return Object.keys(TEXTOS[idioma] || {}).sort();
    },
    aplicar: function (raiz) {
      aplicarRaiz(raiz);
    },
    definir: definir,
    aoTrocar: function (fn) {
      ouvintes.push(fn);
    },
  };
})();
