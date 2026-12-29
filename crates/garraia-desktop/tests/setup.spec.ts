/**
 * Garra Setup (#2088, S05) — tela "Verificar meu computador" sem Tauri.
 *
 * Abre `ui/setup.html` por file:// com um `window.__TAURI__` falso e prova:
 *   1. o clique chama `setup_verificar_computador` UMA vez e a tela mostra o
 *      modelo, o nível, o tamanho e os motivos que o core devolveu;
 *   2. sonda inconclusiva aparece como "Não foi possível medir" — nunca "0"
 *      nem "sem GPU" (a regra da #2088: ausência não é veredito);
 *   3. comando que falha mostra erro acionável, reabilita o botão e uma nova
 *      tentativa renderiza o resultado (o invoke é repetido);
 *   4. durante a sonda o botão fica desabilitado e o status visível.
 *
 * Seletores `data-testid` estáveis. Nenhum gateway sobe; script externo por
 * causa da CSP `script-src 'self'`.
 */
import { readFileSync } from 'node:fs';
import { test, expect, type Page } from '@playwright/test';

const PAGE_URL = new URL('../ui/setup.html', import.meta.url).href;

/** Fake `window.__TAURI__`, instalado ANTES de a pagina carregar. */
async function instalarTauriFalso(page: Page) {
  await page.addInitScript(() => {
    const invokes: Array<{ cmd: string; args: unknown }> = [];
    (window as unknown as { __invokes: typeof invokes }).__invokes = invokes;
    const cfg = () =>
      ((window as unknown as { __cfg?: Record<string, unknown> }).__cfg || {});
    // Eventos da casca (#2091, S25): a tela assina `setup://wa-estado` e
    // `setup://wa-fim`; o teste dispara pelo `window.__emit`.
    const ouvintes: Record<string, Array<(e: { payload: unknown }) => void>> = {};
    (window as unknown as { __emit: (n: string, p: unknown) => void }).__emit = (
      nome: string,
      payload: unknown,
    ) => {
      for (const cb of ouvintes[nome] || []) cb({ payload });
    };
    (window as unknown as { __TAURI__: unknown }).__TAURI__ = {
      event: {
        listen(nome: string, cb: (e: { payload: unknown }) => void) {
          (ouvintes[nome] = ouvintes[nome] || []).push(cb);
          return Promise.resolve(() => {
            ouvintes[nome] = (ouvintes[nome] || []).filter((x) => x !== cb);
          });
        },
      },
      core: {
        invoke(cmd: string, args: unknown) {
          invokes.push({ cmd, args });
          const porComando = (cfg().porComando || {}) as Record<string, unknown[]>;
          const fila = porComando[cmd];
          if (fila) {
            const proxima = fila.length > 0 ? fila.shift() : undefined;
            return new Promise((resolve, reject) => {
              setTimeout(() => {
                const marcada = proxima as
                  | { __rejeitar?: string; __rejeitarCom?: unknown }
                  | undefined;
                if (marcada && marcada.__rejeitar !== undefined) {
                  reject(new Error(marcada.__rejeitar));
                } else if (marcada && marcada.__rejeitarCom !== undefined) {
                  // Comando `Result<_, Vista>`: o Tauri rejeita com o objeto
                  // serializado, não com um `Error`.
                  reject(marcada.__rejeitarCom);
                } else {
                  resolve(proxima);
                }
              }, Number((proxima as { __atrasoMs?: number } | undefined)?.__atrasoMs ?? cfg().delayMs ?? 0));
            });
          }
          if (cmd !== 'setup_verificar_computador') {
            return Promise.resolve();
          }
          // `__cfg.respostas` e uma fila: cada chamada consome a proxima.
          const respostas = (cfg().respostas as unknown[]) || [];
          const proxima = respostas.length > 0 ? respostas.shift() : undefined;
          const delay = Number(cfg().delayMs || 0);
          return new Promise((resolve, reject) => {
            setTimeout(() => {
              if (proxima instanceof Error) reject(proxima);
              else resolve(proxima);
            }, delay);
          });
        },
      },
    };
  });
}

function diagnostico(over: Record<string, unknown> = {}) {
  return {
    cpu: { estado: 'ok', detalhe: '8 threads logicas, 16.0 GiB de RAM, X86_64' },
    gpu: { estado: 'ok', detalhe: 'NVIDIA com 8.0 GiB de VRAM' },
    disco: { estado: 'ok', detalhe: '120.0 GiB livres' },
    runtime: { estado: 'nenhum' },
    memoria_bytes: 8 * 1024 * 1024 * 1024,
    recomendacao: {
      modelo: {
        nome: 'qwen2.5:7b-instruct-q4_K_M',
        parametros_bilhoes: 7,
        quantizacao: 'Q4_K_M',
        tamanho_bytes: 4.7 * 1024 * 1024 * 1024,
        kv_cache_bytes: 2 * 1024 * 1024 * 1024,
        contexto_tokens: 32768,
        licenca: 'Apache-2.0',
      },
      nivel: 'recomendado',
      margem_bytes: 1024 * 1024 * 1024,
      motivos: [
        'cabe nos 8.0 GiB de VRAM com margem',
        'licenca aberta (Apache-2.0)',
      ],
    },
    ...over,
  };
}

test('verifica o computador uma vez e mostra modelo, nivel e motivos', async ({ page }) => {
  await instalarTauriFalso(page);
  await page.addInitScript((diag) => {
    (window as unknown as { __cfg: unknown }).__cfg = { respostas: [diag] };
  }, diagnostico());
  await page.goto(PAGE_URL);

  await expect(page.getByTestId('diagnostico')).toBeHidden();
  await page.getByTestId('btn-verificar').click();

  await expect(page.getByTestId('diagnostico')).toBeVisible();
  await expect(page.getByTestId('diag-cpu-valor')).toHaveText('OK');
  await expect(page.getByTestId('diag-gpu-detalhe')).toContainText('NVIDIA com 8.0 GiB');
  await expect(page.getByTestId('diag-memoria-valor')).toHaveText('8.0 GiB');
  await expect(page.getByTestId('diag-recomendacao-valor')).toHaveText(
    'qwen2.5:7b-instruct-q4_K_M',
  );
  await expect(page.getByTestId('diag-recomendacao-detalhe')).toContainText('Recomendado');
  await expect(page.getByTestId('diag-recomendacao-detalhe')).toContainText('4.7 GiB');
  await expect(page.getByTestId('diag-motivos').locator('li')).toHaveCount(2);
  await expect(page.getByTestId('diag-motivos')).toContainText('VRAM com margem');
  await expect(page.getByTestId('verificar-status')).toBeHidden();
  await expect(page.getByTestId('btn-verificar')).toBeEnabled();

  const invokes = await page.evaluate(
    () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
  );
  expect(invokes.filter((i) => i.cmd === 'setup_verificar_computador')).toHaveLength(1);
});

test('sonda inconclusiva nunca aparece como zero nem inventa GPU ausente', async ({ page }) => {
  await instalarTauriFalso(page);
  await page.addInitScript((diag) => {
    (window as unknown as { __cfg: unknown }).__cfg = { respostas: [diag] };
  }, diagnostico({
    cpu: { estado: 'desconhecida', detalhe: 'sonda incompleta: cpu=None, ram=None' },
    gpu: { estado: 'desconhecida', detalhe: 'sonda de GPU inconclusiva' },
    disco: { estado: 'desconhecida', detalhe: 'espaco livre nao sondado' },
    memoria_bytes: null,
    recomendacao: {
      modelo: {
        nome: 'qwen2.5:1.5b-instruct-q4_K_M',
        parametros_bilhoes: 1.5,
        quantizacao: 'Q4_K_M',
        tamanho_bytes: 1.1 * 1024 * 1024 * 1024,
        kv_cache_bytes: 1024 * 1024 * 1024,
        contexto_tokens: 32768,
        licenca: 'Apache-2.0',
      },
      nivel: 'desconhecido',
      margem_bytes: 0,
      motivos: ['memoria nao sondada: nao da para garantir que cabe'],
    },
  }));
  await page.goto(PAGE_URL);
  await page.getByTestId('btn-verificar').click();

  await expect(page.getByTestId('diag-cpu-valor')).toHaveText('Não foi possível medir');
  await expect(page.getByTestId('diag-gpu-valor')).toHaveText('Não foi possível medir');
  await expect(page.getByTestId('diag-disco-valor')).toHaveText('Não foi possível medir');
  await expect(page.getByTestId('diag-memoria-valor')).toHaveText('Não foi possível medir');
  await expect(page.getByTestId('diag-recomendacao-detalhe')).toContainText(
    'Não foi possível concluir',
  );
  await expect(page.getByTestId('diag-motivos')).toContainText('nao sondada');

  // A regra da issue: nada de zero, nada de "sem GPU" quando a sonda falhou.
  const corpo = await page.locator('body').innerText();
  expect(corpo).not.toContain('0.0 GiB');
  expect(corpo).not.toContain('GPU ausente');
});

test('comando que falha mostra erro acionavel e a nova tentativa funciona', async ({ page }) => {
  await instalarTauriFalso(page);
  await page.addInitScript((diag) => {
    (window as unknown as { __cfg: unknown }).__cfg = {
      respostas: [new Error('sondar o host: sem permissao'), diag],
    };
  }, diagnostico());
  await page.goto(PAGE_URL);

  await page.getByTestId('btn-verificar').click();
  await expect(page.getByTestId('verificar-erro')).toBeVisible();
  await expect(page.getByTestId('verificar-erro')).toContainText('sem permissao');
  await expect(page.getByTestId('verificar-erro')).toContainText('Tente de novo');
  await expect(page.getByTestId('btn-verificar')).toBeEnabled();
  await expect(page.getByTestId('verificar-status')).toBeHidden();
  await expect(page.getByTestId('diagnostico')).toBeHidden();

  await page.getByTestId('btn-verificar').click();
  await expect(page.getByTestId('diagnostico')).toBeVisible();
  await expect(page.getByTestId('verificar-erro')).toBeHidden();
  // O erro anterior nao pode continuar na tela por cima do resultado novo.
  await expect(page.getByTestId('diag-recomendacao-valor')).toHaveText(
    'qwen2.5:7b-instruct-q4_K_M',
  );

  const invokes = await page.evaluate(
    () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
  );
  expect(invokes.filter((i) => i.cmd === 'setup_verificar_computador')).toHaveLength(2);
});

test('durante a sonda o botao fica desabilitado e o status visivel', async ({ page }) => {
  await instalarTauriFalso(page);
  await page.addInitScript((diag) => {
    (window as unknown as { __cfg: unknown }).__cfg = { delayMs: 400, respostas: [diag] };
  }, diagnostico());
  await page.goto(PAGE_URL);

  const botao = page.getByTestId('btn-verificar');
  await botao.click();
  await expect(page.getByTestId('verificar-status')).toBeVisible();
  await expect(page.getByTestId('verificar-status')).toContainText('Sondando');
  await expect(botao).toBeDisabled();

  await expect(page.getByTestId('diagnostico')).toBeVisible({ timeout: 5000 });
  await expect(page.getByTestId('verificar-status')).toBeHidden();
  await expect(botao).toBeEnabled();
  await expect(botao).toHaveText('Verificar de novo');
});

/** Resposta de `setup_atualizacao_preparar` (#2085, S02). */
function preparo(over: Record<string, unknown> = {}) {
  return {
    herdadas: ['idioma', 'destino', 'identidade'],
    divergencias: [],
    checkpoint: {
      versao: 1,
      intencao: 'atualizar',
      etapas: {
        idioma: 'validado',
        destino: 'validado',
        preparacao: 'nao_iniciado',
        inteligencia: 'nao_iniciado',
        identidade: 'validado',
        canal: 'nao_iniciado',
        teste_conversa: 'nao_iniciado',
      },
      concluido: false,
      versao_programa: '0.5.4',
    },
    ...over,
  };
}

async function comRespostaPreparo(page: Page, resposta: unknown, delayMs = 0) {
  await instalarTauriFalso(page);
  await page.addInitScript(
    ([r, d]) => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: { setup_atualizacao_preparar: [r] },
        delayMs: d,
      };
    },
    [resposta, delayMs] as [unknown, number],
  );
  await page.goto(PAGE_URL);
}

test('preparar a atualizacao mostra o que foi herdado e nao pede idioma de novo', async ({ page }) => {
  await comRespostaPreparo(page, preparo());
  await expect(page.getByTestId('preparo')).toBeHidden();
  await page.getByTestId('btn-preparar').click();

  await expect(page.getByTestId('preparo')).toBeVisible();
  const herdadas = page.getByTestId('preparo-herdadas');
  await expect(herdadas.locator('li')).toHaveCount(3);
  await expect(herdadas).toContainText('Idioma');
  await expect(herdadas).toContainText('Destino');
  await expect(herdadas).toContainText('Identidade');
  await expect(page.getByTestId('preparo-resumo')).toContainText('não vai pedir');
  await expect(page.getByTestId('preparar-erro')).toBeHidden();
  await expect(page.getByTestId('btn-preparar')).toBeEnabled();

  const invokes = await page.evaluate(
    () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
  );
  expect(invokes.filter((i) => i.cmd === 'setup_atualizacao_preparar')).toHaveLength(1);
});

test('divergencias da atualizacao aparecem com as duas versoes e o processo em uso', async ({ page }) => {
  await comRespostaPreparo(page, preparo({
    herdadas: ['idioma', 'destino'],
    divergencias: [
      { tipo: 'versao_diferente', registrada: '0.5.4', encontrada: '0.6.0' },
      { tipo: 'processo_em_execucao' },
    ],
  }));
  await page.getByTestId('btn-preparar').click();

  const divs = page.getByTestId('preparo-divergencias');
  await expect(divs.locator('li')).toHaveCount(2);
  await expect(divs).toContainText('0.5.4');
  await expect(divs).toContainText('0.6.0');
  await expect(divs).toContainText('já está rodando');
  // Divergencia nao some com a lista de herdadas, e nao vira erro fatal.
  await expect(page.getByTestId('preparo-herdadas').locator('li')).toHaveCount(2);
  await expect(page.getByTestId('preparar-erro')).toBeHidden();
});

test('cofre ilegivel tem texto proprio e nao vira o generico', async ({ page }) => {
  await comRespostaPreparo(page, preparo({
    herdadas: [],
    divergencias: [
      { tipo: 'cofre_ilegivel' },
    ],
  }));
  await page.getByTestId('btn-preparar').click();

  const divs = page.getByTestId('preparo-divergencias');
  await expect(divs.locator('li')).toHaveCount(1);
  await expect(divs).toContainText('recusou a leitura');
  await expect(divs).not.toContainText('não reconhecida');
  await expect(page.getByTestId('preparar-erro')).toBeHidden();
});

test('credencial perdida e cofre trancado tem texto proprio, nao o generico', async ({ page }) => {
  await comRespostaPreparo(page, preparo({
    herdadas: [],
    divergencias: [
      { tipo: 'credencial_perdida', estado: 'nao_configurado' },
      { tipo: 'credencial_bloqueada' },
    ],
  }));
  await page.getByTestId('btn-preparar').click();

  const divs = page.getByTestId('preparo-divergencias');
  await expect(divs.locator('li')).toHaveCount(2);
  await expect(divs).toContainText('não está mais no cofre');
  await expect(divs).toContainText('nao_configurado');
  await expect(divs).toContainText('trancado');
  await expect(divs).not.toContainText('não reconhecida');
  await expect(page.getByTestId('preparar-erro')).toBeHidden();
});

test('reinicio do computador tem texto proprio e avisa do servico do sistema', async ({ page }) => {
  await comRespostaPreparo(page, preparo({
    herdadas: [],
    divergencias: [
      { tipo: 'reinicio_do_sistema', modo_inicio: 'servico_sistema' },
    ],
  }));
  await page.getByTestId('btn-preparar').click();

  const divs = page.getByTestId('preparo-divergencias');
  await expect(divs.locator('li')).toHaveCount(1);
  await expect(divs).toContainText('computador foi reiniciado');
  await expect(divs).toContainText('serviço do sistema');
  await expect(divs).toContainText('desbloqueie');
  await expect(divs).not.toContainText('não reconhecida');
  await expect(page.getByTestId('preparar-erro')).toBeHidden();
});

test('preparo ja feito nao repete etapas nem inventa heranca', async ({ page }) => {
  await comRespostaPreparo(page, preparo({ herdadas: [] }));
  await page.getByTestId('btn-preparar').click();

  await expect(page.getByTestId('preparo')).toBeVisible();
  await expect(page.getByTestId('preparo-herdadas').locator('li')).toHaveCount(0);
  await expect(page.getByTestId('preparo-resumo')).toContainText('já estava preparada');
  await expect(page.getByTestId('btn-preparar')).toBeEnabled();
});

test('falha ao preparar mostra erro acionavel e a nova tentativa funciona', async ({ page }) => {
  await comRespostaPreparo(page, { __rejeitar: 'o Setup ainda nao tem escolhas gravadas' });
  await page.getByTestId('btn-preparar').click();

  await expect(page.getByTestId('preparar-erro')).toBeVisible();
  await expect(page.getByTestId('preparar-erro')).toContainText('escolhas gravadas');
  await expect(page.getByTestId('btn-preparar')).toBeEnabled();
  await expect(page.getByTestId('preparo')).toBeHidden();
  expect(
    await page.evaluate(() => document.body.innerText.includes('Preparando')),
  ).toBe(false);

  await page.evaluate((resposta: unknown) => {
    const cfg = (window as unknown as { __cfg: { porComando: Record<string, unknown[]> } }).__cfg;
    cfg.porComando.setup_atualizacao_preparar.push(resposta);
  }, preparo());
  await page.getByTestId('btn-preparar').click();
  await expect(page.getByTestId('preparo')).toBeVisible();
  await expect(page.getByTestId('preparar-erro')).toBeHidden();
  await expect(page.getByTestId('preparo-resumo')).toContainText('não vai pedir');
});

// ---- Canais (#2091, S08) ---------------------------------------------------
// O picker vem do core; a tela so desenha. Regras travadas aqui: o chat do app
// nao pode ser desmarcado, e canal escolhido aparece como "Pendente" — nunca
// como "Conversa aprovada", porque escolher nao e aprovar.

function picker(opcoes: Array<{ id: string; inicial: boolean }>) {
  return { opcoes };
}

function resumoDaEtapa(estadoTelegram: string) {
  return {
    linhas: [
      { canal: 'telegram', estado: estadoTelegram },
      { canal: 'whatsapp', estado: 'nao_configurado' },
    ],
    so_chat_local: false,
    tem_pendencia: true,
  };
}

async function comPicker(
  page: Page,
  respostas: Record<string, unknown[]>,
) {
  await instalarTauriFalso(page);
  await page.addInitScript((cfg: unknown) => {
    (window as unknown as { __cfg: unknown }).__cfg = cfg;
  }, { porComando: respostas });
  await page.goto(PAGE_URL);
}

test('picker vem do core e o chat do app nao pode ser desmarcado', async ({ page }) => {
  await comPicker(page, {
    setup_canais_opcoes: [picker([
      { id: 'chat_local', inicial: true },
      { id: 'telegram', inicial: false },
      { id: 'whatsapp', inicial: false },
    ])],
  });

  await expect(page.getByTestId('canais-opcoes')).toBeVisible();
  const local = page.getByTestId('canal-chat_local');
  await expect(local).toBeChecked();
  await expect(local).toBeDisabled();
  await expect(page.getByTestId('canal-telegram')).not.toBeChecked();
  await expect(page.getByTestId('canais-opcoes')).toContainText('Telegram');
  await expect(page.getByTestId('canais-opcoes')).toContainText('WhatsApp');
});

test('canal escolhido aparece como pendente e nunca como conversa aprovada', async ({ page }) => {
  await comPicker(page, {
    setup_canais_opcoes: [picker([
      { id: 'chat_local', inicial: true },
      { id: 'telegram', inicial: false },
      { id: 'whatsapp', inicial: false },
    ])],
    setup_canais_resumo: [resumoDaEtapa('pendente')],
  });

  await page.getByTestId('canal-telegram').check();
  await page.getByTestId('btn-canais-resumo').click();

  await expect(page.getByTestId('canais-resumo')).toBeVisible();
  const telegram = page.getByTestId('canais-linhas').locator('li', { hasText: 'Telegram' });
  await expect(telegram).toContainText('Pendente');
  await expect(telegram.locator('.estado')).toHaveAttribute('data-estado', 'pendente');
  await expect(page.getByTestId('canais-pendencia')).toContainText('falta conectar');
  const corpo = await page.locator('body').innerText();
  expect(corpo).not.toContain('Conversa aprovada');

  const invokes = await page.evaluate(
    () =>
      (window as unknown as { __invokes: Array<{ cmd: string; args: { escolhidos?: string[] } }> })
        .__invokes,
  );
  const chamada = invokes.filter((i) => i.cmd === 'setup_canais_resumo');
  expect(chamada).toHaveLength(1);
  expect(chamada[0].args.escolhidos).toEqual(['chat_local', 'telegram']);
});

test('falha no resumo de canais mostra erro acionavel e reabilita o botao', async ({ page }) => {
  await comPicker(page, {
    setup_canais_opcoes: [picker([
      { id: 'chat_local', inicial: true },
      { id: 'telegram', inicial: false },
    ])],
    setup_canais_resumo: [{ __rejeitar: 'a seleção inclui um canal que o Setup não oferece' }],
  });

  await page.getByTestId('btn-canais-resumo').click();

  await expect(page.getByTestId('canais-erro')).toBeVisible();
  await expect(page.getByTestId('canais-erro')).toContainText('não oferece');
  await expect(page.getByTestId('btn-canais-resumo')).toBeEnabled();
  await expect(page.getByTestId('canais-resumo')).toBeHidden();
});

test.describe('#2091 — bot do Telegram verificado na tela', () => {
  // Montado por partes: o literal inteiro não aparece no fonte, e o secret
  // scanning não o confunde com um token real.
  const TOKEN = ['123456789', 'AAFakeTokenParaTeste_naoEhReal'].join(':');

  async function comTelegram(page: Page, respostas: Record<string, unknown[]> = {}) {
    await comPicker(page, {
      setup_canais_opcoes: [picker([
        { id: 'chat_local', inicial: true },
        { id: 'telegram', inicial: false },
      ])],
      ...respostas,
    });
  }

  test('token verificado mostra @usuario do bot e nunca ecoa o token', async ({ page }) => {
    await comTelegram(page, {
      setup_canais_verificar_telegram: [{ id: 123456789, usuario: 'GarraDoMichel_bot' }],
    });

    await page.getByTestId('canais-telegram-token').fill(TOKEN);
    await page.getByTestId('btn-canais-telegram-verificar').click();

    await expect(page.getByTestId('canais-telegram-resultado')).toBeVisible();
    await expect(page.getByTestId('canais-telegram-resultado')).toContainText('@GarraDoMichel_bot');
    await expect(page.getByTestId('canais-telegram-erro')).toBeHidden();
    await expect(page.getByTestId('btn-canais-telegram-verificar')).toBeEnabled();

    const invokes = await page.evaluate(
      () =>
        (window as unknown as { __invokes: Array<{ cmd: string; args: { token?: string } }> })
          .__invokes,
    );
    const chamada = invokes.filter((i) => i.cmd === 'setup_canais_verificar_telegram');
    expect(chamada).toHaveLength(1);
    expect(chamada[0].args.token).toBe(TOKEN);

    const corpo = await page.locator('body').innerText();
    expect(corpo).not.toContain(TOKEN);
    expect(corpo).not.toContain('AAFakeToken');
  });

  test('associacao persistida mostra o bot dono sem pedir o token de novo', async ({ page }) => {
    await comTelegram(page, {
      setup_canais_associacao_estado: [
        { estado: 'associado', bot_usuario: 'GarraDoMichel_bot', dono_usuario_id: 42424 },
      ],
    });

    const linha = page.getByTestId('canais-telegram-associacao');
    await expect(linha).toBeVisible();
    await expect(linha).toContainText('@GarraDoMichel_bot');
    await expect(page.getByTestId('canais-telegram-resultado')).toBeHidden();
  });

  test('documento ilegivel aparece como recomecar e nunca como associado', async ({ page }) => {
    await comTelegram(page, {
      setup_canais_associacao_estado: [{ estado: 'recomecar', motivo: 'documento_invalido' }],
    });

    const linha = page.getByTestId('canais-telegram-associacao');
    await expect(linha).toBeVisible();
    await expect(linha).toContainText('refaça o pareamento');
    await expect(linha).not.toContainText('Associação ativa');
  });

  test('sem documento a linha nao afirma associacao', async ({ page }) => {
    await comTelegram(page, {
      setup_canais_associacao_estado: [{ estado: 'primeiro_pareamento' }],
    });

    await expect(page.getByTestId('canais-telegram-associacao')).toBeHidden();
  });

  test('falha da verificacao pede conferir o token sem repeti-lo na tela', async ({ page }) => {
    await comTelegram(page, {
      setup_canais_verificar_telegram: [
        { __rejeitar: 'o token do bot não foi aceito pelo Telegram (401)' },
      ],
    });

    await page.getByTestId('canais-telegram-token').fill(TOKEN);
    await page.getByTestId('btn-canais-telegram-verificar').click();

    await expect(page.getByTestId('canais-telegram-erro')).toBeVisible();
    await expect(page.getByTestId('canais-telegram-erro')).toContainText('não foi aceito');
    await expect(page.getByTestId('canais-telegram-resultado')).toBeHidden();
    await expect(page.getByTestId('btn-canais-telegram-verificar')).toBeEnabled();

    const corpo = await page.locator('body').innerText();
    expect(corpo).not.toContain(TOKEN);
  });

  test('falha da verificacao tambem nao deixa o token no campo', async ({ page }) => {
    await comTelegram(page, {
      setup_canais_verificar_telegram: [
        { __rejeitar: 'o token do bot não foi aceito pelo Telegram (401)' },
      ],
    });

    await page.getByTestId('canais-telegram-token').fill(TOKEN);
    await page.getByTestId('btn-canais-telegram-verificar').click();

    await expect(page.getByTestId('canais-telegram-erro')).toBeVisible();
    // Recusado, o token nao fica parado na tela: a proxima tentativa parte de
    // um valor novo. Na verificacao aceita o campo permanece de proposito,
    // porque o pareamento le o mesmo token logo abaixo.
    await expect(page.getByTestId('canais-telegram-token')).toHaveValue('');
    await expect(page.getByTestId('btn-canais-telegram-verificar')).toBeEnabled();
  });

  test('token vazio pede o token e nao chama o core', async ({ page }) => {
    await comTelegram(page);

    await page.getByTestId('btn-canais-telegram-verificar').click();

    await expect(page.getByTestId('canais-telegram-erro')).toBeVisible();
    await expect(page.getByTestId('canais-telegram-erro')).toContainText('Informe o token');

    const invokes = await page.evaluate(
      () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
    );
    expect(invokes.filter((i) => i.cmd === 'setup_canais_verificar_telegram')).toHaveLength(0);
  });
});

// ---- Pareamento do Telegram (#2087, S04-v) --------------------------------
// A tela conduz a sessao que a casca abriu (`setup_canais_telegram_parear` /
// `setup_canais_telegram_pulsar`). Regras travadas aqui:
//   1. link, prazo e tentativas vem do core — a tela nao inventa codigo nem
//      prazo, e o token digitado nunca volta para o texto da pagina;
//   2. o pulso e ritmo da tela e PARA quando o contrato diz `terminada`:
//      intervalo vazando chamaria o Telegram para sempre;
//   3. `associado` so com `persistencia == "gravada"`; gravacao que falhou e
//      erro acionavel, nunca sucesso;
//   4. falha de leitura tem mensagem por codigo e NAO encerra o intervalo — o
//      cursor nao andou, entao a proxima passada ainda pode associar.
test.describe('#2087 — pareamento do Telegram na tela', () => {
  const TOKEN = ['208700000', 'AAFakePairToken_naoEhReal'].join(':');
  const AGORA = Date.parse('2026-12-19T18:00:00Z') / 1000;
  const LINK = 'https://t.me/GarraTeste_bot?start=abc123';

  function guiaAguardando(over: Record<string, unknown> = {}) {
    return {
      estado: 'aguardando',
      link: LINK,
      expira_em: AGORA + 600,
      tentativas_restantes: 3,
      ...over,
    };
  }

  function pulso(over: Record<string, unknown> = {}) {
    return {
      guia: guiaAguardando(),
      persistencia: 'nao_aplicavel',
      falha_de_leitura: null,
      terminada: false,
      ...over,
    };
  }

  async function comPareamento(page: Page, respostas: Record<string, unknown[]>) {
    await instalarTauriFalso(page);
    await page.addInitScript((cfg: unknown) => {
      (window as unknown as { __cfg: unknown }).__cfg = cfg;
    }, { porComando: respostas });
    // Relogio fixo: o prazo exibido e `expira_em - agora`, e o intervalo do
    // pulso anda por `runFor` em vez de esperar 3 s de verdade.
    await page.clock.install({ time: new Date('2026-12-19T18:00:00Z') });
    await page.goto(PAGE_URL);
    await page.clock.runFor(1);
  }

  async function invocarPareamento(page: Page) {
    await page.getByTestId('canais-telegram-token').fill(TOKEN);
    await page.getByTestId('btn-canais-telegram-parear').click();
    await page.clock.runFor(1);
  }

  function invokesDe(page: Page, cmd: string) {
    return page.evaluate(
      (alvo: string) =>
        (
          window as unknown as { __invokes: Array<{ cmd: string; args: { token?: string } }> }
        ).__invokes.filter((i) => i.cmd === alvo),
      cmd,
    );
  }

  test('parear envia o token e mostra o link, o prazo e as tentativas do core', async ({
    page,
  }) => {
    await comPareamento(page, {
      setup_canais_opcoes: [{ opcoes: [{ id: 'chat_local', inicial: true }] }],
      setup_canais_telegram_parear: [guiaAguardando()],
    });

    await invocarPareamento(page);

    await expect(page.getByTestId('canais-telegram-pareamento')).toBeVisible();
    await expect(page.getByTestId('canais-telegram-link')).toHaveAttribute('href', LINK);
    await expect(page.getByTestId('canais-telegram-link')).toContainText('Abrir conversa do bot');
    await expect(page.getByTestId('canais-telegram-prazo')).toContainText('10 min');
    await expect(page.getByTestId('canais-telegram-prazo')).toContainText('3 tentativa');
    await expect(page.getByTestId('canais-telegram-pareamento-estado')).toContainText('Aguardando');
    await expect(page.getByTestId('btn-canais-telegram-parear')).toBeEnabled();

    const chamadas = await invokesDe(page, 'setup_canais_telegram_parear');
    expect(chamadas).toHaveLength(1);
    expect(chamadas[0].args.token).toBe(TOKEN);

    const corpo = await page.locator('body').innerText();
    expect(corpo).not.toContain(TOKEN);
    expect(corpo).not.toContain('AAFakePairToken');
  });

  test('pulso que associa mostra sucesso e encerra o intervalo', async ({ page }) => {
    await comPareamento(page, {
      setup_canais_opcoes: [{ opcoes: [{ id: 'chat_local', inicial: true }] }],
      setup_canais_telegram_parear: [guiaAguardando()],
      setup_canais_telegram_pulsar: [
        pulso(),
        pulso({ guia: { estado: 'associado' }, persistencia: 'gravada', terminada: true }),
      ],
    });

    await invocarPareamento(page);
    await page.clock.runFor(3000);
    await expect(page.getByTestId('canais-telegram-pareamento-estado')).toContainText('Aguardando');

    await page.clock.runFor(3000);
    await expect(page.getByTestId('canais-telegram-pareamento-estado')).toContainText(
      'associação gravada',
    );
    await expect(page.getByTestId('canais-telegram-link')).toBeHidden();

    const pulsos = await invokesDe(page, 'setup_canais_telegram_pulsar');
    expect(pulsos).toHaveLength(2);

    // Intervalo encerrado: mais tempo nao dispara nova consulta.
    await page.clock.runFor(9000);
    expect(await invokesDe(page, 'setup_canais_telegram_pulsar')).toHaveLength(2);
  });

  test('falha de leitura aparece pelo codigo e o intervalo continua', async ({ page }) => {
    await comPareamento(page, {
      setup_canais_opcoes: [{ opcoes: [{ id: 'chat_local', inicial: true }] }],
      setup_canais_telegram_parear: [guiaAguardando()],
      setup_canais_telegram_pulsar: [
        pulso({ falha_de_leitura: 'rede' }),
        pulso({ guia: { estado: 'associado' }, persistencia: 'gravada', terminada: true }),
      ],
    });

    await invocarPareamento(page);
    await page.clock.runFor(3000);

    await expect(page.getByTestId('canais-telegram-pareamento-erro')).toBeVisible();
    await expect(page.getByTestId('canais-telegram-pareamento-erro')).toContainText('rede');
    await expect(page.getByTestId('canais-telegram-pareamento-estado')).toContainText('Aguardando');

    await page.clock.runFor(3000);
    await expect(page.getByTestId('canais-telegram-pareamento-estado')).toContainText(
      'associação gravada',
    );
    expect(await invokesDe(page, 'setup_canais_telegram_pulsar')).toHaveLength(2);
  });

  test('persistencia que falhou nunca aparece como associacao', async ({ page }) => {
    await comPareamento(page, {
      setup_canais_opcoes: [{ opcoes: [{ id: 'chat_local', inicial: true }] }],
      setup_canais_telegram_parear: [guiaAguardando()],
      setup_canais_telegram_pulsar: [
        pulso({ guia: { estado: 'associado' }, persistencia: 'falhou', terminada: true }),
      ],
    });

    await invocarPareamento(page);
    await page.clock.runFor(3000);

    await expect(page.getByTestId('canais-telegram-pareamento-erro')).toBeVisible();
    await expect(page.getByTestId('canais-telegram-pareamento-erro')).toContainText(
      'não foi possível gravar',
    );
    const corpo = await page.locator('body').innerText();
    expect(corpo).not.toContain('associação gravada');
    expect(corpo).not.toContain('AAFakePairToken');
  });

  test('codigo encerrado explica o motivo e nao deixa link para tras', async ({ page }) => {
    await comPareamento(page, {
      setup_canais_opcoes: [{ opcoes: [{ id: 'chat_local', inicial: true }] }],
      setup_canais_telegram_parear: [guiaAguardando()],
      setup_canais_telegram_pulsar: [
        pulso({
          guia: { estado: 'encerrada', motivo: 'expirado' },
          persistencia: 'nao_aplicavel',
          terminada: true,
        }),
      ],
    });

    await invocarPareamento(page);
    await page.clock.runFor(3000);

    await expect(page.getByTestId('canais-telegram-pareamento-estado')).toContainText('expirou');
    await expect(page.getByTestId('canais-telegram-link')).toBeHidden();
    await page.clock.runFor(9000);
    expect(await invokesDe(page, 'setup_canais_telegram_pulsar')).toHaveLength(1);
  });

  test('token vazio pede o token e nao abre pareamento', async ({ page }) => {
    await comPareamento(page, {
      setup_canais_opcoes: [{ opcoes: [{ id: 'chat_local', inicial: true }] }],
    });

    await page.getByTestId('btn-canais-telegram-parear').click();
    await page.clock.runFor(1);

    await expect(page.getByTestId('canais-telegram-erro')).toBeVisible();
    await expect(page.getByTestId('canais-telegram-erro')).toContainText('Informe o token');
    await expect(page.getByTestId('canais-telegram-pareamento')).toBeHidden();
    expect(await invokesDe(page, 'setup_canais_telegram_parear')).toHaveLength(0);
  });

  test('token digitado sai do campo depois de abrir a espera', async ({ page }) => {
    await comPareamento(page, {
      setup_canais_opcoes: [{ opcoes: [{ id: 'chat_local', inicial: true }] }],
      setup_canais_telegram_parear: [guiaAguardando()],
    });

    await invocarPareamento(page);

    await expect(page.getByTestId('canais-telegram-token')).toHaveValue('');
    const corpo = await page.locator('body').innerText();
    expect(corpo).not.toContain(TOKEN);
  });

  test('falha ao abrir a espera tambem tira o token do campo', async ({ page }) => {
    await comPareamento(page, {
      setup_canais_opcoes: [{ opcoes: [{ id: 'chat_local', inicial: true }] }],
      setup_canais_telegram_parear: [
        { __rejeitar: 'o token do bot não foi aceito pelo Telegram (401)' },
      ],
    });

    await invocarPareamento(page);

    await expect(page.getByTestId('canais-telegram-erro')).toBeVisible();
    await expect(page.getByTestId('canais-telegram-erro')).toContainText('não foi aceito');
    await expect(page.getByTestId('btn-canais-telegram-parear')).toBeEnabled();
    // O token cumpriu o papel dele, mesmo recusado: nao fica na tela para a
    // proxima tentativa reler um segredo que o Telegram acabou de recusar.
    await expect(page.getByTestId('canais-telegram-token')).toHaveValue('');

    const corpo = await page.locator('body').innerText();
    expect(corpo).not.toContain(TOKEN);
  });

  test('cancelar encerra a espera, para o pulso e explica o motivo', async ({ page }) => {
    await comPareamento(page, {
      setup_canais_opcoes: [{ opcoes: [{ id: 'chat_local', inicial: true }] }],
      setup_canais_telegram_parear: [guiaAguardando()],
      setup_canais_telegram_cancelar: [{ estado: 'encerrada', motivo: 'cancelado' }],
    });

    await invocarPareamento(page);
    await expect(page.getByTestId('btn-canais-telegram-cancelar')).toBeVisible();

    await page.getByTestId('btn-canais-telegram-cancelar').click();
    await page.clock.runFor(1);

    expect(await invokesDe(page, 'setup_canais_telegram_cancelar')).toHaveLength(1);
    await expect(page.getByTestId('canais-telegram-pareamento-estado')).toContainText('cancelado');
    await expect(page.getByTestId('canais-telegram-link')).toBeHidden();
    await expect(page.getByTestId('btn-canais-telegram-cancelar')).toBeHidden();
    await expect(page.getByTestId('canais-telegram-token')).toHaveValue('');

    // Espera encerrada: mais tempo nao dispara consulta ao Telegram.
    await page.clock.runFor(9000);
    expect(await invokesDe(page, 'setup_canais_telegram_pulsar')).toHaveLength(0);
  });
});

test.describe('#2090 — Garra Cloud em breve', () => {
  test('mostra "Em breve" nos quatro idiomas e não oferece nem lê conexão', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.goto(PAGE_URL);

    for (const [idioma, rotulo] of [
      ['pt_br', 'Em breve'],
      ['en', 'Coming soon'],
      ['es', 'Próximamente'],
      ['fr', 'Bientôt disponible'],
    ]) {
      await page.getByTestId('setup-idioma').selectOption(idioma);
      await expect(page.getByTestId('nuvem-em-breve')).toBeVisible();
      await expect(page.getByTestId('nuvem-em-breve')).toContainText(rotulo);
      await expect(page.getByTestId('nuvem-controles')).toBeHidden();
    }
    const invokes = await page.evaluate(
      () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
    );
    // A tela carregou de fato: sem isto, a lista vazia passaria.
    expect(invokes.map((i) => i.cmd)).toContain('setup_credenciais_estado');
    expect(invokes.filter((i) => i.cmd.startsWith('setup_nuvem_'))).toHaveLength(0);
  });
});

test.describe('#2090 — conexão Cloud na tela', () => {
  // O fluxo segue pronto atrás de NUVEM_DISPONIVEL: estes testes ligam a chave
  // no arquivo servido, para ele não apodrecer até o serviço publicar o login.
  test.beforeEach(async ({ page }) => {
    await page.route('**/ui/setup.js', async (rota) => {
      const fonte = readFileSync(new URL('../ui/setup.js', import.meta.url), 'utf8');
      const ligado = fonte.replace('NUVEM_DISPONIVEL = false', 'NUVEM_DISPONIVEL = true');
      expect(ligado).not.toBe(fonte);
      await rota.fulfill({ contentType: 'text/javascript', body: ligado });
    });
  });

  async function comVista(page: Page, vista: unknown, delayMs = 0) {
    await instalarTauriFalso(page);
    await page.addInitScript(
      ([v, d]) => {
        (window as unknown as { __cfg: unknown }).__cfg = {
          porComando: { setup_nuvem_estado: [v] },
          delayMs: d,
        };
      },
      [vista, delayMs] as [unknown, number],
    );
    await page.goto(PAGE_URL);
  }

  test('contrato incompatível pede atualizar o aplicativo e nunca aparece como conectado', async ({ page }) => {
    await comVista(page, {
      estado: 'incompativel',
      codigo: 'contrato_incompativel',
      mensagem:
        'O Garra Cloud respondeu com o contrato 2, e este aplicativo fala o 1. Atualize o aplicativo para conectar.',
      acao: 'atualizar_aplicativo',
      contrato_cliente: 1,
    });

    await expect(page.getByTestId('nuvem-valor')).toHaveText('Atualização necessária');
    await expect(page.getByTestId('nuvem-mensagem')).toContainText('Atualize o aplicativo');
    await expect(page.getByTestId('nuvem-atualizar')).toBeVisible();

    const corpo = await page.locator('body').innerText();
    expect(corpo).not.toContain('Conectado');
    // O botão de reconectar não pode ser oferecido como se resolvesse.
    await expect(page.getByTestId('btn-nuvem-atualizar')).toHaveText('Ler estado da conexão');
  });

  test('indisponível pede tentar de novo, com texto diferente de incompatível', async ({ page }) => {
    await comVista(page, {
      estado: 'indisponivel',
      codigo: 'indisponivel',
      mensagem: 'O Garra Cloud está indisponível agora. Tente de novo em alguns minutos.',
      acao: 'tentar_de_novo',
      contrato_cliente: 1,
    });

    await expect(page.getByTestId('nuvem-valor')).toHaveText('Serviço indisponível');
    await expect(page.getByTestId('nuvem-mensagem')).toContainText('Tente de novo');
    await expect(page.getByTestId('nuvem-atualizar')).toBeHidden();
  });

  test('desconectado é o estado inicial e não mostra aviso de atualização', async ({ page }) => {
    await comVista(page, {
      estado: 'desconectado',
      codigo: 'desconectado',
      mensagem: 'Sem conexão com o Garra Cloud.',
      acao: 'conectar',
      contrato_cliente: 1,
    });

    await expect(page.getByTestId('nuvem-valor')).toHaveText('Sem conexão');
    await expect(page.getByTestId('nuvem-atualizar')).toBeHidden();
    // Sem conta conectada não há o que desconectar (o botão existe na tela,
    // apenas não é oferecido).
    await expect(page.getByTestId('btn-nuvem-desconectar')).toHaveCount(1);
    await expect(page.getByTestId('btn-nuvem-desconectar')).toBeHidden();
  });

  test('sessao conectada mostra ate quando vale e renova pelo gesto', async ({ page }) => {
    // Sem prazo na vista (#2090, S108) a tela nao avisava que a sessao estava
    // perto de vencer: o usuario so descobria quando tudo ja tinha expirado.
    const agora = Math.floor(Date.now() / 1000);
    await instalarTauriFalso(page);
    await page.addInitScript(
      (t) => {
        (window as unknown as { __cfg: unknown }).__cfg = {
          porComando: {
            setup_nuvem_estado: [
              {
                estado: 'conectada',
                codigo: 'conectada',
                mensagem: 'Conta e modelo autorizados.',
                acao: null,
                contrato_cliente: 1,
                confirmacao: null,
                expira_em: t + 600,
              },
            ],
            setup_nuvem_renovar: [
              {
                estado: 'conectada',
                codigo: 'conectada',
                mensagem: 'Conta e modelo autorizados.',
                acao: null,
                contrato_cliente: 1,
                confirmacao: null,
                expira_em: t + 1200,
              },
            ],
          },
        };
      },
      agora,
    );
    await page.goto(PAGE_URL);

    await expect(page.getByTestId('nuvem-prazo')).toBeVisible();
    await expect(page.getByTestId('nuvem-prazo')).toContainText('10 min');
    await expect(page.getByTestId('btn-nuvem-renovar')).toBeVisible();

    await page.getByTestId('btn-nuvem-renovar').click();

    await expect(page.getByTestId('nuvem-prazo')).toContainText('20 min');
    await expect(page.getByTestId('nuvem-valor')).toHaveText('Conectado');
    const renovacoes = await page.evaluate(
      () =>
        (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes.filter(
          (i) => i.cmd === 'setup_nuvem_renovar',
        ).length,
    );
    expect(renovacoes).toBe(1);
  });

  test('vista sem prazo nao inventa validade nem oferece renovar', async ({ page }) => {
    // Payload sem `expira_em` (sessao nao conectada, ou core antigo): a tela
    // nao pode desenhar validade que o core nao deu.
    await comVista(page, {
      estado: 'conectada',
      codigo: 'conectada',
      mensagem: 'Conta e modelo autorizados.',
      acao: null,
      contrato_cliente: 1,
    });

    await expect(page.getByTestId('nuvem-valor')).toHaveText('Conectado');
    await expect(page.getByTestId('nuvem-prazo')).toBeHidden();
    await expect(page.getByTestId('btn-nuvem-renovar')).toBeHidden();
  });

  test('conectado oferece desconectar e o clique devolve a tela a sem conexão', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.addInitScript(() => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: {
          setup_nuvem_estado: [
            {
              estado: 'conectada',
              codigo: 'conectada',
              mensagem: 'Conta e modelo autorizados.',
              acao: null,
              contrato_cliente: 1,
            },
          ],
          setup_nuvem_desconectar: [
            {
              estado: 'desconectado',
              codigo: 'desconectado',
              mensagem: 'Sem conexão com o Garra Cloud.',
              acao: 'conectar',
              contrato_cliente: 1,
            },
          ],
        },
      };
    });
    await page.goto(PAGE_URL);

    await expect(page.getByTestId('nuvem-valor')).toHaveText('Conectado');
    await expect(page.getByTestId('btn-nuvem-desconectar')).toBeVisible();
    await page.getByTestId('btn-nuvem-desconectar').click();

    await expect(page.getByTestId('nuvem-valor')).toHaveText('Sem conexão');
    await expect(page.getByTestId('btn-nuvem-desconectar')).toBeHidden();
    const invokes = await page.evaluate(
      () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
    );
    expect(invokes.filter((i) => i.cmd === 'setup_nuvem_desconectar')).toHaveLength(1);
  });

  test('logout que nao apagou a copia do cofre nao le como sem conexao', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.addInitScript(() => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: {
          setup_nuvem_estado: [
            {
              estado: 'conectada',
              codigo: 'conectada',
              mensagem: 'Conta e modelo autorizados.',
              acao: null,
              contrato_cliente: 1,
            },
          ],
          setup_nuvem_desconectar: [
            {
              estado: 'desconectado',
              codigo: 'logout_nao_persistido',
              mensagem:
                'A sessão foi encerrada neste aplicativo, mas a cópia guardada no cofre não pôde ser apagada (cofre bloqueado).',
              acao: 'desbloquear_cofre',
              contrato_cliente: 1,
            },
            {
              estado: 'desconectado',
              codigo: 'desconectado',
              mensagem: 'Sem conexão com o Garra Cloud.',
              acao: 'conectar',
              contrato_cliente: 1,
            },
          ],
        },
      };
    });
    await page.goto(PAGE_URL);

    await page.getByTestId('btn-nuvem-desconectar').click();

    // Nomear o codigo novo: "Sem conexao" faria o usuario achar que o logout
    // persistiu, e reabrir o app restauraria a sessao.
    await expect(page.getByTestId('nuvem-valor')).toHaveText('Logout só neste aplicativo');
    await expect(page.getByTestId('nuvem-mensagem')).toContainText('cópia guardada no cofre');
    // Nao oferecer reconectar por cima de uma sessao que ainda existe no cofre.
    await expect(page.getByTestId('btn-nuvem-conectar')).toBeHidden();
    // A mensagem pede "resolva o cofre e saia de novo": sem o botao de sair,
    // o proprio pedido fica impossivel de atender e a copia do cofre fica la.
    await expect(page.getByTestId('btn-nuvem-desconectar')).toBeVisible();
    await expect(page.getByTestId('btn-nuvem-desconectar')).toBeEnabled();

    await page.getByTestId('btn-nuvem-desconectar').click();
    await expect(page.getByTestId('nuvem-valor')).toHaveText('Sem conexão');
    const invokes: Array<{ cmd: string }> = await page.evaluate(
      () =>
        (window as unknown as { __invokes: Array<{ cmd: string; args: unknown }> }).__invokes,
    );
    expect(invokes.filter((i) => i.cmd === 'setup_nuvem_desconectar')).toHaveLength(2);
  });

  test('sessao conectada mas nao persistida nomeia o estado e oferece concluir de novo', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.addInitScript(() => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: {
          setup_nuvem_estado: [
            {
              estado: 'conectada',
              codigo: 'conectada_nao_persistida',
              mensagem:
                'O Garra Cloud está conectado neste aplicativo, mas a sessão não pôde ser guardada no cofre (cofre bloqueado). Libere o cofre e conecte de novo para que o vínculo sobreviva ao reinício.',
              acao: 'desbloquear_cofre',
              contrato_cliente: 1,
            },
          ],
          setup_nuvem_concluir: [
            {
              estado: 'conectada',
              codigo: 'conectada',
              mensagem: 'Conta e modelo autorizados.',
              acao: null,
              contrato_cliente: 1,
            },
          ],
        },
      };
    });
    await page.goto(PAGE_URL);

    // "Estado desconhecido" nao pode ser o texto de uma sessao que VALE agora:
    // o vinculo so nao sobrevive ao reinicio enquanto o cofre nao abrir.
    await expect(page.getByTestId('nuvem-valor')).toHaveText('Conectado, mas não salvo');
    // A mensagem manda "libere o cofre e conecte de novo": sem gesto na tela o
    // pedido fica impossivel de atender e a sessao some ao fechar o app.
    const concluir = page.getByTestId('btn-nuvem-concluir');
    await expect(concluir).toBeVisible();
    await concluir.click();

    await expect(page.getByTestId('nuvem-valor')).toHaveText('Conectado');
    await expect(concluir).toBeHidden();
    const invokes: Array<{ cmd: string }> = await page.evaluate(
      () =>
        (window as unknown as { __invokes: Array<{ cmd: string; args: unknown }> }).__invokes,
    );
    expect(invokes.filter((i) => i.cmd === 'setup_nuvem_concluir')).toHaveLength(1);
  });

  test('conta diferente nomeia o estado e oferece desconectar para trocar de conta', async ({ page }) => {
    await comVista(page, {
      estado: 'conectada',
      codigo: 'conta_diferente_exige_desconectar',
      mensagem:
        'Este login é de outra conta. Desconecte a conta atual antes de conectar esta.',
      acao: 'desconectar',
      contrato_cliente: 1,
    });

    await expect(page.getByTestId('nuvem-valor')).toHaveText('Outra conta conectada');
    await expect(page.getByTestId('btn-nuvem-desconectar')).toBeVisible();
  });

  test('mesma conta em outra instância nomeia o estado sem oferecer desconectar', async ({ page }) => {
    await comVista(page, {
      estado: 'conectada',
      codigo: 'outra_instancia_exige_confirmacao',
      mensagem:
        'Esta conta já está conectada em outra instância. Confirme para trocar de instância.',
      acao: 'confirmar_outra_instancia',
      contrato_cliente: 1,
    });

    await expect(page.getByTestId('nuvem-valor')).toHaveText('Conta em outra instância');
    await expect(page.getByTestId('btn-nuvem-desconectar')).toBeHidden();
    // A recusa pede uma confirmação explícita: se a tela não desenha o gesto,
    // o usuário fica preso num aviso que não tem como atender.
    await expect(page.getByTestId('btn-nuvem-confirmar-instancia')).toBeVisible();
  });

  test('navegador indisponível mostra o link da conexão para abrir à mão e deixa reconectar', async ({
    page,
  }) => {
    // O core manda `acao: abrir_link` quando o navegador do sistema não abriu.
    // A mensagem pede "abra o link da conexão você mesmo": a tela precisa ter o
    // link para mostrar/copiar, senão a instrução fica impossível de cumprir.
    const url =
      'https://garra.cloud/oauth/authorize?state=estado-de-teste&code_challenge=desafio123&redirect_uri=http%3A%2F%2F127.0.0.1%3A5555%2Fcallback';
    await comVista(page, {
      estado: 'desconectado',
      codigo: 'navegador_indisponivel',
      mensagem:
        'Não foi possível abrir o navegador neste computador. Abra o link da conexão você mesmo.',
      acao: 'abrir_link',
      contrato_cliente: 1,
      url_abrir: url,
    });

    await expect(page.getByTestId('nuvem-mensagem')).toContainText('Abra o link');
    const link = page.getByTestId('nuvem-link');
    await expect(link).toBeVisible();
    await expect(link).toHaveValue(url);
    // Tela reaberta no meio da espera: reconectar troca o login pendente.
    await expect(page.getByTestId('btn-nuvem-conectar')).toBeVisible();
  });

  test('login em espera mostra o link quando o navegador não abre e conclui com o retorno', async ({
    page,
  }) => {
    // `setup_nuvem_login` só responde quando o navegador volta: durante a espera
    // o link vem de `setup_nuvem_estado`, com a porta de retorno ainda aberta.
    const url = 'https://garra.cloud/oauth/authorize?state=em-espera&code_challenge=desafio123';
    await instalarTauriFalso(page);
    await page.addInitScript((u) => {
      const vista = (codigo: string, acao: string | null, extra = {}) => ({
        estado: 'desconectado',
        codigo,
        mensagem: codigo,
        acao,
        contrato_cliente: 1,
        ...extra,
      });
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: {
          setup_nuvem_estado: [
            vista('desconectado', 'conectar'),
            vista('aguardando_navegador', null),
            vista('navegador_indisponivel', 'abrir_link', { url_abrir: u }),
          ],
          setup_nuvem_login: [vista('aguardando_conta', 'concluir_conexao', { __atrasoMs: 5000 })],
        },
      };
    }, url);
    await page.goto(PAGE_URL);

    await page.getByTestId('btn-nuvem-conectar').click();
    await expect(page.getByTestId('nuvem-link')).toHaveValue(url);
    await expect(page.getByTestId('nuvem-valor')).toHaveText('Aguardando o navegador');
    await expect(page.getByTestId('nuvem-erro')).toBeHidden();

    await expect(page.getByTestId('nuvem-valor')).toHaveText('Aguardando confirmação da conta', {
      timeout: 10_000,
    });
    await expect(page.getByTestId('nuvem-link')).toBeHidden();
    await expect(page.getByTestId('nuvem-link')).toHaveValue('');
  });

  test('com o link na tela, conectar de novo troca o login e o antigo não pinta por cima', async ({
    page,
  }) => {
    await instalarTauriFalso(page);
    await page.addInitScript(() => {
      const vista = (codigo: string, acao: string | null, extra = {}) => ({
        estado: 'desconectado',
        codigo,
        mensagem: codigo,
        acao,
        contrato_cliente: 1,
        ...extra,
      });
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: {
          setup_nuvem_estado: [
            vista('desconectado', 'conectar'),
            vista('navegador_indisponivel', 'abrir_link', { url_abrir: 'https://garra.cloud/a' }),
          ],
          setup_nuvem_login: [
            { __rejeitarCom: vista('expirado', 'recomecar'), __atrasoMs: 3000 },
            vista('aguardando_conta', 'concluir_conexao'),
          ],
        },
      };
    });
    await page.goto(PAGE_URL);

    const conectar = page.getByTestId('btn-nuvem-conectar');
    await conectar.click();
    await expect(page.getByTestId('nuvem-link')).toBeVisible();
    await expect(conectar).toBeEnabled();
    await conectar.click();
    await expect(page.getByTestId('nuvem-valor')).toHaveText('Aguardando confirmação da conta');

    // Passa do instante em que o primeiro login responde.
    await page.waitForTimeout(3200);
    await expect(page.getByTestId('nuvem-valor')).toHaveText('Aguardando confirmação da conta');
    await expect(page.getByTestId('nuvem-erro')).toBeHidden();
  });

  test('link de abrir à mão só aparece com a ação abrir_link e URL não vazia', async ({
    page,
  }) => {
    await comVista(page, {
      estado: 'desconectado',
      codigo: 'navegador_indisponivel',
      mensagem: 'Abra o link da conexão você mesmo.',
      acao: 'abrir_link',
      contrato_cliente: 1,
    });

    await expect(page.getByTestId('nuvem-link')).toBeHidden();

    // URL presente sem a ação: o campo é exclusivo de `abrir_link`.
    await comVista(page, {
      estado: 'desconectado',
      codigo: 'desconectado',
      mensagem: 'Sem conexão com o Garra Cloud.',
      acao: 'conectar',
      contrato_cliente: 1,
      url_abrir: 'https://garra.cloud/oauth/authorize?state=velho',
    });

    await expect(page.getByTestId('nuvem-link')).toBeHidden();
  });

  test('confirmar outra instância chama o comando uma vez e desenha a conexão aceita', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.addInitScript(() => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: {
          setup_nuvem_estado: [
            {
              estado: 'conectada',
              codigo: 'outra_instancia_exige_confirmacao',
              mensagem:
                'Esta conta já está conectada em outra instância. Confirme para trocar de instância.',
              acao: 'confirmar_outra_instancia',
              contrato_cliente: 1,
            },
          ],
          setup_nuvem_confirmar: [
            {
              estado: 'conectada',
              codigo: 'conectada',
              mensagem: 'Conectado ao Garra Cloud na conta e na instância autorizadas.',
              acao: null,
              contrato_cliente: 1,
            },
          ],
        },
      };
    });
    await page.goto(PAGE_URL);

    const confirmar = page.getByTestId('btn-nuvem-confirmar-instancia');
    await expect(confirmar).toBeVisible();
    await expect(confirmar).toHaveText('Confirmar troca de instância');
    await confirmar.click();

    await expect(page.getByTestId('nuvem-valor')).toHaveText('Conectado');
    await expect(confirmar).toBeHidden();
    await expect(page.getByTestId('btn-nuvem-desconectar')).toBeVisible();
    const invokes = await page.evaluate(
      () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
    );
    expect(invokes.filter((i) => i.cmd === 'setup_nuvem_confirmar')).toHaveLength(1);
  });

  test('confirmação sem recusa pendente mostra a recusa do core e mantém o gesto utilizável', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.addInitScript(() => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: {
          setup_nuvem_estado: [
            {
              estado: 'conectada',
              codigo: 'outra_instancia_exige_confirmacao',
              mensagem:
                'Esta conta já está conectada em outra instância. Confirme para trocar de instância.',
              acao: 'confirmar_outra_instancia',
              contrato_cliente: 1,
            },
          ],
          setup_nuvem_confirmar: [
            {
              __rejeitarCom: {
                estado: 'conectada',
                codigo: 'conectada',
                mensagem: 'Conectado ao Garra Cloud na conta e na instância autorizadas.',
                acao: null,
                contrato_cliente: 1,
              },
            },
          ],
        },
      };
    });
    await page.goto(PAGE_URL);

    const confirmar = page.getByTestId('btn-nuvem-confirmar-instancia');
    await confirmar.click();

    await expect(page.getByTestId('nuvem-erro')).toBeVisible();
    await expect(page.getByTestId('nuvem-erro')).toContainText('Não foi possível confirmar');
    await expect(page.getByTestId('nuvem-valor')).toHaveText('Conectado');
    await expect(confirmar).toBeHidden();
    await expect(confirmar).toBeEnabled();
  });

  test('falha do comando mostra erro e mantém o botão utilizável', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.addInitScript(() => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: { setup_nuvem_estado: [{ __rejeitar: 'ponte indisponivel' }] },
      };
    });
    await page.goto(PAGE_URL);

    await expect(page.getByTestId('nuvem-erro')).toBeVisible();
    await expect(page.getByTestId('nuvem-erro')).toContainText('ponte indisponivel');
    await expect(page.getByTestId('btn-nuvem-atualizar')).toBeEnabled();
  });

  test('sem conexão oferece conectar e o clique abre o login no navegador uma vez', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.addInitScript(() => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: {
          setup_nuvem_estado: [
            {
              estado: 'desconectado',
              codigo: 'desconectado',
              mensagem: 'Sem conexão com o Garra Cloud.',
              acao: 'conectar',
              contrato_cliente: 1,
            },
          ],
          setup_nuvem_login: [
            {
              estado: 'aguardando_conta',
              codigo: 'aguardando_conta',
              mensagem:
                'Login recebido. Falta confirmar a conta, a instância e o modelo autorizados.',
              acao: 'concluir_conexao',
              contrato_cliente: 1,
            },
          ],
        },
      };
    });
    await page.goto(PAGE_URL);

    await expect(page.getByTestId('btn-nuvem-conectar')).toBeVisible();
    await expect(page.getByTestId('btn-nuvem-conectar')).toHaveText('Conectar ao Garra Cloud');
    await page.getByTestId('btn-nuvem-conectar').click();

    await expect(page.getByTestId('nuvem-valor')).toHaveText('Aguardando confirmação da conta');
    await expect(page.getByTestId('btn-nuvem-conectar')).toBeHidden();

    const invokes = await page.evaluate(
      () =>
        (window as unknown as { __invokes: Array<{ cmd: string; args: Record<string, unknown> }> })
          .__invokes,
    );
    const logins = invokes.filter((i) => i.cmd === 'setup_nuvem_login');
    expect(logins).toHaveLength(1);
    const args = logins[0].args;
    expect(args.base).toBe('https://garra.cloud');
    // state e verifier vêm da tela com entropia do navegador e alfabeto PKCE;
    // o desafio S256 é derivado no core a partir do verifier (#2090, S07).
    expect(String(args.state)).toMatch(/^[0-9a-f]{32}$/);
    expect(String(args.verifier)).toMatch(/^[0-9a-f]{64}$/);
    expect(args.state).not.toBe(args.verifier);
  });

  test('aguardando conta oferece concluir e o clique prova a sessão sem mandar identidade', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.addInitScript(() => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: {
          setup_nuvem_estado: [
            {
              estado: 'desconectado',
              codigo: 'desconectado',
              mensagem: 'Sem conexão com o Garra Cloud.',
              acao: 'conectar',
              contrato_cliente: 1,
            },
          ],
          setup_nuvem_login: [
            {
              estado: 'aguardando_conta',
              codigo: 'aguardando_conta',
              mensagem:
                'Login recebido. Falta confirmar a conta, a instância e o modelo autorizados.',
              acao: 'concluir_conexao',
              contrato_cliente: 1,
            },
          ],
          setup_nuvem_concluir: [
            {
              estado: 'conectada',
              codigo: 'conectada',
              mensagem: 'Conectado ao Garra Cloud na conta e na instância autorizadas.',
              acao: null,
              contrato_cliente: 1,
            },
          ],
        },
      };
    });
    await page.goto(PAGE_URL);

    await page.getByTestId('btn-nuvem-conectar').click();
    await expect(page.getByTestId('nuvem-valor')).toHaveText('Aguardando confirmação da conta');
    // O login sozinho não conecta: falta o gesto de concluir (#2090, S106).
    await expect(page.getByTestId('btn-nuvem-concluir')).toBeVisible();
    await expect(page.getByTestId('btn-nuvem-concluir')).toHaveText('Concluir conexão');

    await page.getByTestId('btn-nuvem-concluir').click();
    await expect(page.getByTestId('nuvem-valor')).toHaveText('Conectado');
    await expect(page.getByTestId('btn-nuvem-concluir')).toBeHidden();

    const invokes = await page.evaluate(
      () =>
        (window as unknown as { __invokes: Array<{ cmd: string; args: Record<string, unknown> }> })
          .__invokes,
    );
    const conclusoes = invokes.filter((i: { cmd: string }) => i.cmd === 'setup_nuvem_concluir');
    expect(conclusoes).toHaveLength(1);
    // A identidade a provar vem da autorização do serviço, não da webview:
    // mandar modelo/instância daqui deixaria a tela escolher o que "prova".
    expect(conclusoes[0].args).toBeUndefined();
  });

  test('aguardando conta mostra a conta, a instância e o modelo que serão confirmados', async ({ page }) => {
    // O texto da etapa manda confirmar conta, instância e modelo. Antes desta
    // fatia (#2090, S107) a tela não mostrava nenhum dos três: confirmar às
    // cegas. A vista traz a autorização do serviço; a tela só desenha.
    await instalarTauriFalso(page);
    await page.addInitScript(() => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: {
          setup_nuvem_estado: [
            {
              estado: 'desconectado',
              codigo: 'desconectado',
              mensagem: 'Sem conexão com o Garra Cloud.',
              acao: 'conectar',
              contrato_cliente: 1,
            },
          ],
          setup_nuvem_login: [
            {
              estado: 'aguardando_conta',
              codigo: 'aguardando_conta',
              mensagem:
                'Login recebido. Falta confirmar a conta, a instância e o modelo autorizados.',
              acao: 'concluir_conexao',
              contrato_cliente: 1,
              confirmacao: {
                conta: 'conta@example.com',
                instancia: 'inst-1',
                modelos: ['modelo-a', 'modelo-b'],
              },
            },
          ],
        },
      };
    });
    await page.goto(PAGE_URL);

    await page.getByTestId('btn-nuvem-conectar').click();
    const bloco = page.getByTestId('nuvem-confirmacao');
    await expect(bloco).toBeVisible();
    await expect(bloco).toContainText('conta@example.com');
    await expect(bloco).toContainText('inst-1');
    await expect(bloco).toContainText('modelo-a, modelo-b');
  });

  test('aguardando conta sem autorização não inventa conta na tela', async ({ page }) => {
    // Sem `confirmacao` (serviço ainda não autorizou), o bloco fica oculto:
    // a tela não preenche conta/instância por conta própria.
    await instalarTauriFalso(page);
    await page.addInitScript(() => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: {
          setup_nuvem_estado: [
            {
              estado: 'desconectado',
              codigo: 'desconectado',
              mensagem: 'Sem conexão com o Garra Cloud.',
              acao: 'conectar',
              contrato_cliente: 1,
            },
          ],
          setup_nuvem_login: [
            {
              estado: 'aguardando_conta',
              codigo: 'aguardando_conta',
              mensagem:
                'Login recebido. Falta confirmar a conta, a instância e o modelo autorizados.',
              acao: 'concluir_conexao',
              contrato_cliente: 1,
            },
          ],
        },
      };
    });
    await page.goto(PAGE_URL);

    await page.getByTestId('btn-nuvem-conectar').click();
    await expect(page.getByTestId('nuvem-valor')).toHaveText('Aguardando confirmação da conta');
    await expect(page.getByTestId('nuvem-confirmacao')).toBeHidden();
  });

  test('conectado e contrato incompatível não oferecem conectar', async ({ page }) => {
    await comVista(page, {
      estado: 'conectada',
      codigo: 'conectada',
      mensagem: 'Conta e modelo autorizados.',
      acao: null,
      contrato_cliente: 1,
    });
    await expect(page.getByTestId('btn-nuvem-conectar')).toBeHidden();

    await comVista(page, {
      estado: 'incompativel',
      codigo: 'contrato_incompativel',
      mensagem:
        'O Garra Cloud respondeu com o contrato 2, e este aplicativo fala o 1. Atualize o aplicativo para conectar.',
      acao: 'atualizar_aplicativo',
      contrato_cliente: 1,
    });
    await expect(page.getByTestId('btn-nuvem-conectar')).toBeHidden();
    await expect(page.getByTestId('btn-nuvem-atualizar')).toBeVisible();
  });

  test('durante o login o botão fica desabilitado e a falha do navegador reabilita', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.addInitScript(() => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        delayMs: 300,
        porComando: {
          setup_nuvem_estado: [
            {
              estado: 'desconectado',
              codigo: 'desconectado',
              mensagem: 'Sem conexão com o Garra Cloud.',
              acao: 'conectar',
              contrato_cliente: 1,
            },
          ],
          setup_nuvem_login: [{ __rejeitar: 'navegador indisponivel' }],
        },
      };
    });
    await page.goto(PAGE_URL);

    const botao = page.getByTestId('btn-nuvem-conectar');
    await botao.click();
    await expect(botao).toBeDisabled();
    await expect(page.getByTestId('nuvem-erro')).toBeVisible();
    await expect(page.getByTestId('nuvem-erro')).toContainText('navegador indisponivel');
    await expect(botao).toBeEnabled();
    // O estado da conexão continua o que o core conhece: falha não inventa "conectado".
    await expect(page.getByTestId('nuvem-valor')).toHaveText('Sem conexão');
  });

  test('recusa do core (Vista) mostra a mensagem dela, nunca [object Object]', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.addInitScript(() => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: {
          setup_nuvem_estado: [
            {
              estado: 'desconectado',
              codigo: 'desconectado',
              mensagem: 'Sem conexão com o Garra Cloud.',
              acao: 'conectar',
              contrato_cliente: 1,
            },
          ],
          setup_nuvem_login: [
            {
              __rejeitarCom: {
                estado: 'desconectado',
                codigo: 'porta_local_indisponivel',
                mensagem: 'A porta local de retorno não abriu. Tente de novo.',
                acao: 'tentar_de_novo',
                contrato_cliente: 1,
              },
            },
          ],
        },
      };
    });
    await page.goto(PAGE_URL);

    const botao = page.getByTestId('btn-nuvem-conectar');
    await botao.click();
    await expect(page.getByTestId('nuvem-erro')).toBeVisible();
    await expect(page.getByTestId('nuvem-erro')).toContainText('A porta local de retorno não abriu');
    await expect(page.getByTestId('nuvem-erro')).not.toContainText('[object Object]');
    await expect(page.getByTestId('nuvem-erro')).not.toContainText('ler o estado');
    await expect(page.getByTestId('nuvem-mensagem')).toContainText('A porta local de retorno não abriu');
    await expect(botao).toBeEnabled();
  });
});

/**
 * Download do artefato (#2085, S02) — progresso, cancelamento e falha
 * acionável na própria janela do Setup. O comando `setup_download_iniciar`
 * já existe; esta fatia é a tela que o chama, escuta `setup://download` e
 * oferece cancelar sem terminal.
 */
async function instalarTauriComDownloadControlado(page: Page) {
  await instalarTauriFalso(page);
  await page.addInitScript(() => {
    const w = window as unknown as {
      __TAURI__: { core: { invoke: (c: string, a?: unknown) => Promise<unknown> }; event: unknown };
      __ev: Record<string, (e: { payload: unknown }) => void>;
      __dl: {
        resolver: (v: unknown) => void;
        rejeitar: (e: unknown) => void;
        pedido?: unknown;
        chamadas?: number;
      };
    };
    w.__ev = {};
    w.__dl = { resolver: () => {}, rejeitar: () => {} };
    w.__TAURI__.event = {
      listen(nome: string, cb: (e: { payload: unknown }) => void) {
        w.__ev[nome] = cb;
        return Promise.resolve(() => {});
      },
    };
    const original = w.__TAURI__.core.invoke;
    w.__TAURI__.core.invoke = (cmd: string, args?: unknown) => {
      if (cmd === 'setup_download_iniciar') {
        w.__dl.pedido = args;
        w.__dl.chamadas = (w.__dl.chamadas || 0) + 1;
        return new Promise((resolver, rejeitar) => {
          w.__dl.resolver = resolver;
          w.__dl.rejeitar = rejeitar;
        });
      }
      return original(cmd, args);
    };
  });
}

test('download mostra progresso, cancela uma vez e conclui verificado', async ({ page }) => {
  await instalarTauriComDownloadControlado(page);
  await page.goto(PAGE_URL);

  await expect(page.getByTestId('download')).toBeHidden();
  await page.evaluate(() => {
    (window as unknown as { setupDownloadIniciar: (p: unknown) => void }).setupDownloadIniciar({
      url: 'https://github.com/michelbr84/GarraRUST/releases/download/v0.6.0/garraia-linux-x86_64',
      parcial: '/tmp/garraia.part',
      destino: '/tmp/garraia',
      total: 2000,
    });
  });

  await expect(page.getByTestId('download')).toBeVisible();
  await expect(page.getByTestId('download-status')).toBeVisible();

  await page.evaluate(() => {
    const w = window as unknown as { __ev: Record<string, (e: unknown) => void> };
    w.__ev['setup://download']({ payload: { baixados: 500, total: 2000 } });
  });
  await expect(page.getByTestId('download-texto')).toContainText('500 B de 2.0 kB');
  await expect(page.getByTestId('download-texto')).toContainText('25%');

  await page.getByTestId('btn-download-cancelar').click();
  await expect(page.getByTestId('download-status')).toContainText('Cancelando');
  await expect(page.getByTestId('btn-download-cancelar')).toBeDisabled();

  const invokes = await page.evaluate(
    () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
  );
  expect(invokes.filter((i) => i.cmd === 'setup_download_cancelar')).toHaveLength(1);

  await page.evaluate(() => {
    const w = window as unknown as { __dl: { resolver: (v: unknown) => void } };
    w.__dl.resolver({ codigo: 'baixado', bytes: 2000, total: 2000, retomou: true, verificado: true });
  });
  await expect(page.getByTestId('download-status')).toContainText('verificado');
  await expect(page.getByTestId('download-status')).toContainText('retomado');
  await expect(page.getByTestId('btn-download-cancelar')).toBeHidden();
});

test('falha do download preserva o parcial e mostra a acao sem terminal', async ({ page }) => {
  await instalarTauriComDownloadControlado(page);
  await page.goto(PAGE_URL);

  await page.evaluate(() => {
    (window as unknown as { setupDownloadIniciar: (p: unknown) => void }).setupDownloadIniciar({
      url: 'https://github.com/michelbr84/GarraRUST/releases/download/v0.6.0/garraia-linux-x86_64',
      parcial: '/tmp/garraia.part',
      destino: '/tmp/garraia',
      total: 4000,
    });
  });

  await page.evaluate(() => {
    const w = window as unknown as { __dl: { rejeitar: (e: unknown) => void } };
    w.__dl.rejeitar({
      codigo: 'sem_espaco',
      mensagem: 'Precisa de 4000 bytes e só há 1000 livres',
      acao: 'libere espaço em disco',
      bytes: 1500,
      total: 4000,
    });
  });

  await expect(page.getByTestId('download-erro')).toBeVisible();
  await expect(page.getByTestId('download-erro')).toContainText('Precisa de 4000 bytes');
  await expect(page.getByTestId('download-erro')).toContainText('libere espaço em disco');
  await expect(page.getByTestId('download-texto')).toContainText('1.5 kB de 4.0 kB');
  await expect(page.getByTestId('btn-download-cancelar')).toBeEnabled();
});

/**
 * Resolução do artefato oficial (#2085, S94) — o clique na tela pede à core o
 * pedido da release da plataforma, decide destino e parcial a partir das
 * escolhas gravadas e só então chama o download. Sem escolhas gravadas nada é
 * baixado; falha da resolução mostra mensagem acionável e permite tentar de
 * novo. A tela nunca monta URL nem checksum sozinha.
 */
async function instalarTauriComEscolhas(
  page: Page,
  escolhas: unknown,
  resolverResposta: unknown,
) {
  await instalarTauriComDownloadControlado(page);
  await page.addInitScript(
    ([esc, pedido]) => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: {
          // Duas leituras: a do idioma ao abrir a tela (#2086) e a do resolver.
          setup_escolhas_ler: [esc, esc],
          setup_download_resolver: [pedido],
        },
      };
    },
    [escolhas, resolverResposta] as const,
  );
}

const ESCOLHAS_TESTE = {
  destino: {
    programa: '/opt/garra',
    dados: '/home/u/.garra',
    modelos: '/home/u/.garra/models',
  },
};

const PEDIDO_RESOLVIDO = {
  asset: 'garraia-linux-x86_64',
  url: 'https://github.com/michelbr84/GarraRUST/releases/download/v0.6.0/garraia-linux-x86_64',
  sha256: 'abcdef0123456789'.repeat(4),
  total: 12345,
};

test('resolver decide destino e baixa o artefato oficial da plataforma', async ({ page }) => {
  await instalarTauriComEscolhas(page, ESCOLHAS_TESTE, PEDIDO_RESOLVIDO);
  await page.goto(PAGE_URL);

  await page.getByTestId('btn-download-resolver').click();

  await expect(page.getByTestId('download-artefato')).toContainText('garraia-linux-x86_64');
  await expect(page.getByTestId('download-artefato')).toContainText('abcdef012345');

  const invokes = await page.evaluate(
    () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
  );
  expect(invokes.filter((i) => i.cmd === 'setup_download_resolver')).toHaveLength(1);

  const pedido = await page.evaluate(
    () => (window as unknown as { __dl: { pedido?: Record<string, unknown> } }).__dl.pedido,
  );
  expect(pedido).toMatchObject({
    url: PEDIDO_RESOLVIDO.url,
    parcial: '/opt/garra/garraia-linux-x86_64.part',
    destino: '/opt/garra/garraia-linux-x86_64',
    total: 12345,
    sha256: PEDIDO_RESOLVIDO.sha256,
  });
});

test('sem escolhas gravadas a tela nao consulta a release nem baixa', async ({ page }) => {
  await instalarTauriComEscolhas(page, null, PEDIDO_RESOLVIDO);
  await page.goto(PAGE_URL);

  await page.getByTestId('btn-download-resolver').click();

  await expect(page.getByTestId('download-erro')).toBeVisible();
  await expect(page.getByTestId('download-erro')).toContainText('destino');

  const invokes = await page.evaluate(
    () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
  );
  expect(invokes.filter((i) => i.cmd === 'setup_download_resolver')).toHaveLength(0);
  expect(invokes.filter((i) => i.cmd === 'setup_download_iniciar')).toHaveLength(0);
});

test('falha ao resolver a release nao baixa e permite tentar de novo', async ({ page }) => {
  await instalarTauriComDownloadControlado(page);
  await page.addInitScript(() => {
    (window as unknown as { __cfg: unknown }).__cfg = {
      porComando: {
        // Duas leituras: a do idioma ao abrir a tela (#2086) e a do resolver.
        setup_escolhas_ler: [
          { destino: { programa: '/opt/garra', dados: '/home/u/.garra', modelos: '/home/u/.garra/models' } },
          { destino: { programa: '/opt/garra', dados: '/home/u/.garra', modelos: '/home/u/.garra/models' } },
        ],
        setup_download_resolver: [{ __rejeitar: 'manifesto da release inacessivel' }],
      },
    };
  });
  await page.goto(PAGE_URL);

  await page.getByTestId('btn-download-resolver').click();

  await expect(page.getByTestId('download-erro')).toContainText('manifesto da release inacessivel');
  await expect(page.getByTestId('download-erro')).toContainText('conexão');
  await expect(page.getByTestId('btn-download-resolver')).toBeEnabled();

  const invokes = await page.evaluate(
    () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
  );
  expect(invokes.filter((i) => i.cmd === 'setup_download_iniciar')).toHaveLength(0);
});
test.describe('#2086 — tela em EN/PT/ES/FR', () => {
  test('os quatro idiomas tem exatamente as mesmas chaves', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.goto(PAGE_URL);
    const chaves = await page.evaluate(() => {
      const g = (window as unknown as {
        GarraIdioma: { idiomas: string[]; chaves: (i: string) => string[] };
      }).GarraIdioma;
      return g.idiomas.map((i) => ({ idioma: i, chaves: g.chaves(i) }));
    });
    expect(chaves.map((c) => c.idioma)).toEqual(['pt_br', 'en', 'es', 'fr']);
    expect(chaves[0].chaves.length).toBeGreaterThan(0);
    for (const c of chaves.slice(1)) {
      expect(c.chaves, `chaves de ${c.idioma}`).toEqual(chaves[0].chaves);
    }
  });

  test('a secao de download tambem troca de idioma, inclusive o progresso', async ({
    page,
  }) => {
    await instalarTauriComDownloadControlado(page);
    await page.goto(PAGE_URL);

    await page.getByTestId('setup-idioma').selectOption('es');
    await expect(page.getByRole('heading', { name: 'Descargar e instalar' })).toBeVisible();
    await expect(page.getByTestId('btn-download-resolver')).toHaveText(
      'Obtener el artefacto oficial',
    );
    await expect(page.getByTestId('btn-download-cancelar')).toHaveText('Cancelar descarga');

    await page.evaluate(() => {
      (window as unknown as { setupDownloadIniciar: (p: unknown) => void }).setupDownloadIniciar({
        url: 'https://github.com/michelbr84/GarraRUST/releases/download/v0.6.0/garraia-linux-x86_64',
        parcial: '/tmp/garraia.part',
        destino: '/tmp/garraia',
        total: 2000,
      });
    });
    await expect(page.getByTestId('download-status')).toHaveText(
      'Descargando el artefacto oficial…',
    );

    await page.evaluate(() => {
      const w = window as unknown as { __ev: Record<string, (e: unknown) => void> };
      w.__ev['setup://download']({ payload: { baixados: 500, total: 2000 } });
    });
    await expect(page.getByTestId('download-texto')).toHaveText('500 B de 2.0 kB (25%)');

    await page.evaluate(() => {
      const w = window as unknown as { __dl: { resolver: (v: unknown) => void } };
      w.__dl.resolver({ codigo: 'baixado', bytes: 2000, total: 2000, verificado: true });
    });
    await expect(page.getByTestId('download-status')).toHaveText('Descarga verificada');
  });

  test('o bloco do bot do Telegram tambem troca de idioma, inclusive o resultado', async ({
    page,
  }) => {
    await instalarTauriFalso(page);
    await page.addInitScript(() => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: {
          setup_canais_opcoes: [[{ id: 'chat_local', inicial: true }]],
          setup_canais_verificar_telegram: [{ id: 1, usuario: 'GarraTeste_bot' }],
        },
      };
    });
    await page.goto(PAGE_URL);
    await page.getByTestId('canais-telegram-token').fill('123:abc');
    await page.getByTestId('btn-canais-telegram-verificar').click();
    await expect(page.getByTestId('canais-telegram-bot')).toHaveText('Bot @GarraTeste_bot confirmado.');

    await page.getByTestId('setup-idioma').selectOption('en');
    await expect(page.getByTestId('btn-canais-telegram-verificar')).toHaveText('Verify bot');
    await expect(page.getByTestId('canais-telegram-bot')).toHaveText('Bot @GarraTeste_bot confirmed.');
  });

  test('trocar o idioma durante a leitura do core nao e desfeito pela resposta', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.addInitScript(() => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        delayMs: 600,
        porComando: {
          setup_escolhas_ler: [
            {
              versao: 1,
              intencao: 'instalar',
              idioma: 'pt_br',
              destino: {
                programa: '/opt/garra',
                dados: '/home/u/.garraia',
                modelos: '/home/u/.garraia/modelos',
              },
              backend: 'garra_cloud',
              identidade: { nome: 'Garra', prompt: null },
              canal: 'nenhum',
              credencial_provedor: false,
              credencial_canal: false,
            },
          ],
        },
      };
    });
    await page.goto(PAGE_URL);
    // A leitura do core ainda esta em voo (600 ms): a pessoa escolhe espanhol.
    await page.getByTestId('setup-idioma').selectOption('es');
    await expect(page.getByTestId('setup-idioma')).toHaveValue('es');

    // Depois que a leitura volta, a escolha continua e chega ao core.
    await expect
      .poll(() =>
        page.evaluate(() =>
          (window as unknown as { __invokes: Array<{ cmd: string; args: unknown }> }).__invokes
            .filter((i) => i.cmd === 'setup_escolhas_gravar')
            .map((i) => (i.args as { escolhas: { idioma: string } }).escolhas.idioma),
        ),
      )
      .toEqual(['es']);
    await expect(page.getByTestId('setup-idioma')).toHaveValue('es');
    expect(await page.locator('html').getAttribute('lang')).toBe('es');
  });

  test('nasce em PT-BR e o seletor mostra os quatro idiomas', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.goto(PAGE_URL);

    await expect(page.getByTestId('setup-idioma')).toHaveValue('pt_br');
    const opcoes = page.getByTestId('setup-idioma').locator('option');
    await expect(opcoes).toHaveCount(4);
    await expect(opcoes).toHaveText([/Português/, /English/, /Español/, /Français/]);
    await expect(page.getByTestId('btn-verificar')).toHaveText('Verificar meu computador');
    expect(await page.locator('html').getAttribute('lang')).toBe('pt-BR');
  });

  test('trocar para inglês repinta a tela toda, inclusive o resultado já exibido', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.addInitScript((diag) => {
      (window as unknown as { __cfg: unknown }).__cfg = { respostas: [diag] };
    }, diagnostico());
    await page.goto(PAGE_URL);

    await page.getByTestId('btn-verificar').click();
    await expect(page.getByTestId('diag-recomendacao-detalhe')).toContainText('Recomendado');

    await page.getByTestId('setup-idioma').selectOption('en');

    await expect(page.getByTestId('btn-verificar')).toHaveText('Check again');
    await expect(page.locator('h1')).toHaveText('Check my computer');
    await expect(page.locator('h2').first()).toHaveText('Update Garra');
    await expect(page.getByTestId('diag-cpu')).toContainText('Processor');
    // O resultado da sonda continua na tela, agora em inglês.
    await expect(page.getByTestId('diag-recomendacao-detalhe')).toContainText('Recommended');
    await expect(page.getByTestId('diag-recomendacao-detalhe')).toContainText('to download');
    await expect(page.getByTestId('diag-recomendacao-detalhe')).not.toContainText('Recomendado');
    expect(await page.locator('html').getAttribute('lang')).toBe('en');
  });

  test('espanhol e francês têm cópia própria (sem herdar o português)', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.goto(PAGE_URL);

    await page.getByTestId('setup-idioma').selectOption('es');
    await expect(page.locator('h1')).toHaveText('Comprobar mi computadora');
    await expect(page.getByTestId('btn-preparar')).toHaveText('Preparar actualización');
    expect(await page.locator('html').getAttribute('lang')).toBe('es');

    await page.getByTestId('setup-idioma').selectOption('fr');
    await expect(page.locator('h1')).toHaveText('Vérifier mon ordinateur');
    await expect(page.getByTestId('btn-preparar')).toHaveText('Préparer la mise à jour');
    expect(await page.locator('html').getAttribute('lang')).toBe('fr');
  });

  test('o idioma gravado nas escolhas do core manda sobre o rascunho local', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.addInitScript(() => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: {
          setup_escolhas_ler: [
            {
              versao: 1,
              intencao: 'instalar',
              idioma: 'fr',
              destino: {
                programa: '/opt/garra',
                dados: '/home/u/.garraia',
                modelos: '/home/u/.garraia/modelos',
              },
              backend: 'garra_cloud',
              identidade: { nome: 'Garra', prompt: null },
              canal: 'nenhum',
              credencial_provedor: false,
              credencial_canal: false,
            },
          ],
        },
      };
      window.localStorage.setItem('garra-setup-idioma', 'en');
    });
    await page.goto(PAGE_URL);

    // O rascunho local dizia "en", mas o core respondeu "fr": o core manda.
    await expect(page.locator('h1')).toHaveText('Vérifier mon ordinateur');
    await expect(page.getByTestId('setup-idioma')).toHaveValue('fr');
  });

  test('escolher idioma grava as escolhas inteiras de volta no core', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.addInitScript(() => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: {
          setup_escolhas_ler: [
            {
              versao: 1,
              intencao: 'instalar',
              idioma: 'pt_br',
              destino: {
                programa: '/opt/garra',
                dados: '/home/u/.garraia',
                modelos: '/home/u/.garraia/modelos',
              },
              backend: 'garra_cloud',
              identidade: { nome: 'Garra', prompt: null },
              canal: 'nenhum',
              credencial_provedor: false,
              credencial_canal: false,
            },
          ],
        },
      };
    });
    await page.goto(PAGE_URL);
    await expect(page.getByTestId('setup-idioma')).toHaveValue('pt_br');

    await page.getByTestId('setup-idioma').selectOption('es');
    await expect
      .poll(() =>
        page.evaluate(() =>
          (window as unknown as { __invokes: Array<{ cmd: string; args: unknown }> }).__invokes
            .filter((i) => i.cmd === 'setup_escolhas_gravar')
            .map((i) => i.args),
        ),
      )
      .toEqual([
        {
          escolhas: {
            versao: 1,
            intencao: 'instalar',
            idioma: 'es',
            destino: {
              programa: '/opt/garra',
              dados: '/home/u/.garraia',
              modelos: '/home/u/.garraia/modelos',
            },
            backend: 'garra_cloud',
            identidade: { nome: 'Garra', prompt: null },
            canal: 'nenhum',
            credencial_provedor: false,
            credencial_canal: false,
          },
        },
      ]);
  });
});

/**
 * Instalação do artefato baixado (#2085, S103).
 *
 * Depois do download verificado a tela oferece o passo de instalação:
 *   1. preparar exige a assinatura publicada (`--sig`) e mostra a ação
 *      autenticada — nunca executa nada nesse clique;
 *   2. ação sem elevação ganha o botão de executar, que manda SÓ o
 *      identificador do preparo (nunca programa/argumentos — revisão de
 *      segurança do #2191) para `setup_instalacao_executar` com a base
 *      escolhida; o preparo é de uso único e o botão some depois;
 *   3. ação com elevação ganha o botão do passo aprovado; o clique manda SÓ o
 *      identificador do preparo para `setup_instalacao_elevar` (o executor
 *      comum recusa `eleva: true`), nunca `setup_instalacao_executar`;
 *   4. recusa da assinatura vira erro acionável, sem botão de executar.
 */
test.describe('instalação do artefato (#2085)', () => {
  const escolhas = {
    versao: 1,
    intencao: 'instalar',
    idioma: 'pt_br',
    destino: {
      programa: '/opt/garra',
      dados: '/home/u/.garraia',
      modelos: '/home/u/.garraia/modelos',
    },
    backend: 'garra_cloud',
    identidade: { nome: 'Garra', prompt: null },
    canal: 'nenhum',
    credencial_provedor: false,
    credencial_canal: false,
  };
  const pedido = {
    asset: 'garraia-linux-x86_64',
    url: 'https://github.com/michelbr84/GarraRUST/releases/download/v0.6.0/garraia-linux-x86_64',
    sha256: 'abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789',
    total: 2000,
    assinatura_url:
      'https://github.com/michelbr84/GarraRUST/releases/download/v0.6.0/garraia-linux-x86_64.sig',
  };

  async function baixarEAbrirInstalacao(page: Page, extras: Record<string, unknown[]>) {
    await instalarTauriFalso(page);
    await page.addInitScript(
      (cfg) => {
        (window as unknown as { __cfg: unknown }).__cfg = cfg;
      },
      {
        porComando: {
          // O carregamento da página já consome a primeira leitura (idioma).
          setup_escolhas_ler: [escolhas, escolhas],
          setup_download_resolver: [pedido],
          setup_download_iniciar: [{ bytes: 2000, total: 2000, verificado: true }],
          ...extras,
        },
      },
    );
    await page.goto(PAGE_URL);
    await page.getByTestId('btn-download-resolver').click();
    await expect(page.getByTestId('download-status')).toContainText('verificado');
    await expect(page.getByTestId('btn-instalar-preparar')).toBeVisible();
  }

  test('preparar confere assinatura e executar manda só o preparo', async ({ page }) => {
    await baixarEAbrirInstalacao(page, {
      setup_instalacao_preparar: [
        {
          preparo: 'preparo-7',
          tipo: 'rodar',
          programa: '/opt/garra/garraia-linux-x86_64',
          argumentos: ['--install', '--nao-interativo'],
          eleva: false,
        },
      ],
      setup_instalacao_executar: [
        {
          tipo: 'rodado',
          programa: '/opt/garra/garraia-linux-x86_64',
          argumentos: ['--install', '--nao-interativo'],
        },
      ],
    });

    await page.getByTestId('btn-instalar-preparar').click();
    await expect(page.getByTestId('instalar-acao')).toBeVisible();
    await expect(page.getByTestId('instalar-acao-texto')).toContainText(
      '/opt/garra/garraia-linux-x86_64',
    );
    await expect(page.getByTestId('btn-instalar-executar')).toBeVisible();
    await expect(page.getByTestId('btn-instalar-elevar')).toBeHidden();

    const preparos = await page.evaluate(() =>
      (window as unknown as { __invokes: Array<{ cmd: string; args: unknown }> }).__invokes.filter(
        (i) => i.cmd === 'setup_instalacao_preparar',
      ),
    );
    expect(preparos).toHaveLength(1);
    expect(preparos[0].args).toEqual({
      asset: 'garraia-linux-x86_64',
      artefato: '/opt/garra/garraia-linux-x86_64',
      assinaturaUrl: pedido.assinatura_url,
    });

    await page.getByTestId('btn-instalar-executar').click();
    await expect(page.getByTestId('instalar-status')).toContainText('Instalador executado');
    const execucoes = await page.evaluate(() =>
      (window as unknown as { __invokes: Array<{ cmd: string; args: unknown }> }).__invokes.filter(
        (i) => i.cmd === 'setup_instalacao_executar',
      ),
    );
    expect(execucoes).toHaveLength(1);
    expect(execucoes[0].args).toEqual({
      preparo: 'preparo-7',
      base: '/opt/garra',
    });
    // Uso único: sem preparar de novo não há segundo clique de executar.
    await expect(page.getByTestId('btn-instalar-executar')).toBeHidden();
  });

  test('ação com elevação ganha o botão do passo aprovado e eleva só o preparo', async ({ page }) => {
    await baixarEAbrirInstalacao(page, {
      setup_instalacao_preparar: [
        {
          preparo: 'preparo-8',
          tipo: 'rodar',
          programa: 'msiexec.exe',
          argumentos: ['/i', 'garraia.msi', '/quiet'],
          eleva: true,
        },
      ],
      setup_instalacao_elevar: [
        { programa: 'msiexec.exe', argumentos: ['/i', 'garraia.msi', '/quiet'] },
      ],
    });

    await page.getByTestId('btn-instalar-preparar').click();
    await expect(page.getByTestId('instalar-acao')).toBeVisible();
    // O executor comum recusa `eleva: true`: a tela não pode oferecê-lo.
    await expect(page.getByTestId('btn-instalar-executar')).toBeHidden();
    await expect(page.getByTestId('btn-instalar-elevar')).toBeVisible();
    await expect(page.getByTestId('instalar-status')).toContainText('administrador');

    await page.getByTestId('btn-instalar-elevar').click();
    await expect(page.getByTestId('instalar-status')).toContainText('concluída');
    const elevares = await page.evaluate(() =>
      (window as unknown as { __invokes: Array<{ cmd: string; args: unknown }> }).__invokes.filter(
        (i) => i.cmd === 'setup_instalacao_elevar',
      ),
    );
    expect(elevares).toHaveLength(1);
    expect(elevares[0].args).toEqual({ preparo: 'preparo-8' });
    const execucoes = await page.evaluate(() =>
      (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes.filter(
        (i) => i.cmd === 'setup_instalacao_executar',
      ),
    );
    expect(execucoes).toHaveLength(0);
    // Uso único: o preparo foi consumido pelo passo aprovado.
    await expect(page.getByTestId('btn-instalar-elevar')).toBeHidden();
    await expect(page.getByTestId('btn-instalar-executar')).toBeHidden();
  });

  test('elevação recusada pelo sistema vira erro, sem executar nada', async ({ page }) => {
    await baixarEAbrirInstalacao(page, {
      setup_instalacao_preparar: [
        {
          preparo: 'preparo-9',
          tipo: 'rodar',
          programa: 'msiexec.exe',
          argumentos: ['/i', 'garraia.msi'],
          eleva: true,
        },
      ],
      setup_instalacao_elevar: [
        { __rejeitar: 'sistema recusou a elevacao: prompt cancelado' },
      ],
    });

    await page.getByTestId('btn-instalar-preparar').click();
    await expect(page.getByTestId('btn-instalar-elevar')).toBeVisible();
    await page.getByTestId('btn-instalar-elevar').click();
    await expect(page.getByTestId('instalar-erro')).toBeVisible();
    await expect(page.getByTestId('instalar-erro')).toContainText('recusou');
    await expect(page.getByTestId('btn-instalar-elevar')).toBeHidden();
  });

  test('assinatura ausente vira erro acionável, sem botão de executar', async ({ page }) => {
    await baixarEAbrirInstalacao(page, {
      setup_instalacao_preparar: [
        { __rejeitar: 'a assinatura do artefato nao foi publicada para esta release' },
      ],
    });

    await page.getByTestId('btn-instalar-preparar').click();
    await expect(page.getByTestId('instalar-erro')).toBeVisible();
    await expect(page.getByTestId('instalar-erro')).toContainText('assinatura');
    await expect(page.getByTestId('btn-instalar-executar')).toBeHidden();
  });
});
// ── Provedor online (#2089, S06) ───────────────────────────────────────────

const CATALOGO = [
  { provedor: 'chatgpt', metodos: ['navegador_oficial'] },
  { provedor: 'openai', metodos: ['chave_api'] },
  { provedor: 'claude', metodos: ['chave_api'] },
  { provedor: 'openrouter', metodos: ['chave_api', 'navegador_oficial'] },
];

test('carrega o catalogo do core e mostra so os metodos que o contrato oferece', async ({ page }) => {
  await instalarTauriFalso(page);
  await page.addInitScript((catalogo) => {
    (window as unknown as { __cfg: unknown }).__cfg = {
      porComando: { setup_provedor_opcoes: [catalogo] },
    };
  }, CATALOGO);
  await page.goto(PAGE_URL);

  await expect(page.getByTestId('provedor-servico').locator('option')).toHaveCount(4);
  await expect(page.getByTestId('provedor-servico')).toHaveValue('chatgpt');
  // ChatGPT e so navegador: sem campo de chave e sem teste nesta tela.
  await expect(page.getByTestId('provedor-chave-campo')).toBeHidden();
  await expect(page.getByTestId('provedor-aviso')).toBeVisible();
  await expect(page.getByTestId('btn-provedor-testar')).toBeDisabled();

  await page.getByTestId('provedor-servico').selectOption('openrouter');
  await expect(page.getByTestId('provedor-metodo').locator('option')).toHaveCount(2);
  await expect(page.getByTestId('provedor-chave-campo')).toBeVisible();
  await expect(page.getByTestId('btn-provedor-testar')).toBeEnabled();

  await page.getByTestId('provedor-servico').selectOption('claude');
  await expect(page.getByTestId('provedor-metodo').locator('option')).toHaveCount(1);
  await expect(page.getByTestId('provedor-metodo')).toHaveValue('chave_api');
});

test('testa o modelo escolhido e mostra credencial, acesso e inferencia', async ({ page }) => {
  await instalarTauriFalso(page);
  await page.addInitScript((catalogo) => {
    (window as unknown as { __cfg: unknown }).__cfg = {
      porComando: {
        setup_provedor_opcoes: [catalogo],
        setup_provedor_testar: [
          {
            proved: true,
            credencial: true,
            acesso: true,
            inferencia: true,
            conteudo: 'RESPOSTA-COMPLETA',
            motivo: null,
          },
        ],
      },
    };
  }, CATALOGO);
  await page.goto(PAGE_URL);

  await page.getByTestId('provedor-servico').selectOption('openai');
  await page.getByTestId('provedor-modelo').fill('modelo-de-teste');
  await page.getByTestId('provedor-chave').fill('chave-de-teste');
  await page.getByTestId('btn-provedor-testar').click();

  await expect(page.getByTestId('provedor-resultado')).toBeVisible();
  await expect(page.getByTestId('provedor-veredito')).toHaveText('Modelo respondeu');
  await expect(page.getByTestId('provedor-resposta')).toContainText('RESPOSTA-COMPLETA');
  await expect(page.getByTestId('provedor-etapas').locator('li')).toHaveCount(3);
  await expect(page.getByTestId('provedor-etapas')).toContainText('✓ Credencial');
  await expect(page.getByTestId('provedor-chave')).toHaveValue('');

  const invokes = await page.evaluate(
    () => (window as unknown as { __invokes: Array<{ cmd: string; args: unknown }> }).__invokes,
  );
  const chamada = invokes.filter((i) => i.cmd === 'setup_provedor_testar');
  expect(chamada).toHaveLength(1);
  expect(chamada[0].args).toEqual({
    provedor: 'openai',
    autenticacao: 'chave_api',
    modelo: 'modelo-de-teste',
    chave: 'chave-de-teste',
  });
});

test('resposta incompleta nao aparece como sucesso; motivo fica visivel', async ({ page }) => {
  await instalarTauriFalso(page);
  await page.addInitScript((catalogo) => {
    (window as unknown as { __cfg: unknown }).__cfg = {
      porComando: {
        setup_provedor_opcoes: [catalogo],
        setup_provedor_testar: [
          {
            proved: false,
            credencial: false,
            acesso: false,
            inferencia: false,
            conteudo: null,
            motivo: 'chave de API vazia',
          },
        ],
      },
    };
  }, CATALOGO);
  await page.goto(PAGE_URL);

  await page.getByTestId('provedor-servico').selectOption('openai');
  await page.getByTestId('provedor-modelo').fill('modelo-de-teste');
  await page.getByTestId('provedor-chave').fill('chave-de-teste');
  await page.getByTestId('btn-provedor-testar').click();

  await expect(page.getByTestId('provedor-veredito')).toHaveText('O modelo não respondeu');
  await expect(page.getByTestId('provedor-resposta')).toHaveText('chave de API vazia');
  await expect(page.getByTestId('provedor-etapas')).toContainText('✗ Resposta completa');
});

test('teste verde guarda a chave no cofre e limpa o campo', async ({ page }) => {
  await instalarTauriFalso(page);
  await page.addInitScript((catalogo) => {
    (window as unknown as { __cfg: unknown }).__cfg = {
      porComando: {
        setup_provedor_opcoes: [catalogo],
        setup_provedor_testar: [
          { proved: true, credencial: true, acesso: true, inferencia: true, conteudo: 'OK', motivo: null },
        ],
        setup_provedor_credencial_gravar: [{ relato: 'gravado', estado: 'configurada' }],
      },
    };
  }, CATALOGO);
  await page.goto(PAGE_URL);

  await page.getByTestId('provedor-servico').selectOption('openai');
  await page.getByTestId('provedor-modelo').fill('modelo-de-teste');
  await page.getByTestId('provedor-chave').fill('chave-de-teste');
  await page.getByTestId('btn-provedor-testar').click();

  // A prova aprovada nao pode terminar com a chave descartada: a casca recebe
  // exatamente o valor transitorio, e a tela diz que ele foi guardado sem
  // repeti-lo.
  await expect(page.getByTestId('provedor-credencial')).toHaveText(
    'Chave guardada no chaveiro do sistema. O app continua conectado depois de reiniciar.',
  );
  await expect(page.getByTestId('provedor-credencial')).toHaveAttribute('data-relato', 'gravado');
  await expect(page.getByTestId('provedor-chave')).toHaveValue('');

  const invokes = await page.evaluate(
    () => (window as unknown as { __invokes: Array<{ cmd: string; args: unknown }> }).__invokes,
  );
  const gravacao = invokes.filter((i) => i.cmd === 'setup_provedor_credencial_gravar');
  expect(gravacao).toHaveLength(1);
  expect(gravacao[0].args).toEqual({
    provedor: 'openai',
    autenticacao: 'chave_api',
    chave: 'chave-de-teste',
  });
  // O valor transitorio saiu do campo e nao reaparece em lugar nenhum da tela.
  await expect(page.getByText('chave-de-teste')).toHaveCount(0);
});

test('teste reprovado nao guarda chave nenhuma', async ({ page }) => {
  await instalarTauriFalso(page);
  await page.addInitScript((catalogo) => {
    (window as unknown as { __cfg: unknown }).__cfg = {
      porComando: {
        setup_provedor_opcoes: [catalogo],
        setup_provedor_testar: [
          { proved: false, credencial: false, acesso: false, inferencia: false, conteudo: null, motivo: 'cota' },
        ],
      },
    };
  }, CATALOGO);
  await page.goto(PAGE_URL);

  await page.getByTestId('provedor-servico').selectOption('openai');
  await page.getByTestId('provedor-modelo').fill('modelo-de-teste');
  await page.getByTestId('provedor-chave').fill('chave-de-teste');
  await page.getByTestId('btn-provedor-testar').click();

  await expect(page.getByTestId('provedor-veredito')).toHaveText('O modelo não respondeu');
  await expect(page.getByTestId('provedor-credencial')).toBeHidden();
  const invokes = await page.evaluate(
    () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
  );
  expect(invokes.filter((i) => i.cmd === 'setup_provedor_credencial_gravar')).toHaveLength(0);
});

test('prova verde com gravacao recusada diz que a chave nao ficou', async ({ page }) => {
  await instalarTauriFalso(page);
  await page.addInitScript((catalogo) => {
    (window as unknown as { __cfg: unknown }).__cfg = {
      porComando: {
        setup_provedor_opcoes: [catalogo],
        setup_provedor_testar: [
          { proved: true, credencial: true, acesso: true, inferencia: true, conteudo: 'OK', motivo: null },
        ],
        setup_provedor_credencial_gravar: [{ __rejeitar: 'cofre_indisponivel' }],
      },
    };
  }, CATALOGO);
  await page.goto(PAGE_URL);

  await page.getByTestId('provedor-servico').selectOption('openai');
  await page.getByTestId('provedor-modelo').fill('modelo-de-teste');
  await page.getByTestId('provedor-chave').fill('chave-de-teste');
  await page.getByTestId('btn-provedor-testar').click();

  // Teste aprovado e credencial nao guardada sao fatos diferentes; a tela
  // precisa dizer o segundo sem apagar o primeiro.
  await expect(page.getByTestId('provedor-veredito')).toHaveText('Modelo respondeu');
  await expect(page.getByTestId('provedor-credencial')).toContainText(
    'A chave passou no teste, mas não foi guardada',
  );
  await expect(page.getByTestId('provedor-credencial')).toContainText('cofre_indisponivel');
  await expect(page.getByTestId('provedor-credencial')).not.toHaveAttribute('data-relato', /.+/);
});

test('modelo vazio recusa antes de chamar a casca', async ({ page }) => {
  await instalarTauriFalso(page);
  await page.addInitScript((catalogo) => {
    (window as unknown as { __cfg: unknown }).__cfg = {
      porComando: { setup_provedor_opcoes: [catalogo] },
    };
  }, CATALOGO);
  await page.goto(PAGE_URL);

  await page.getByTestId('provedor-servico').selectOption('openai');
  await page.getByTestId('provedor-chave').fill('chave-de-teste');
  await page.getByTestId('btn-provedor-testar').click();

  await expect(page.getByTestId('provedor-erro')).toHaveText('Informe o modelo antes de testar.');
  const invokes = await page.evaluate(
    () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
  );
  expect(invokes.filter((i) => i.cmd === 'setup_provedor_testar')).toHaveLength(0);
});

// ---- WhatsApp na tela (#2091, S25) -----------------------------------------
// O QR ja vem do sidecar (matriz) e a casca ja expoe
// `setup_canais_whatsapp_{estado,iniciar,cancelar}`. O que estes testes travam:
//   1. reabrir a tela com pareamento em andamento redesenha o QR;
//   2. o numero digitado e o modo escolhido (proprio/dedicado) vao como
//      argumento; sem modo a tela nao chama a casca — ela nunca escolhe em
//      silencio o papel do numero, nem manda `confirmoExterno` (essa e a
//      confirmacao do #1824 para config de OUTRA instalacao, nao "numero
//      dedicado");
//   3. um QR novo do sidecar (expiracao) redesenha sem reiniciar a tela;
//   4. falha mostra o codigo e deixa reconectar;
//   5. cancelar limpa a matriz e volta ao estado sem QR;
//   6. reabrir devolve o modo do vinculo ao seletor, e a marca `qr_expirou`
//      da vista avisa que o QR na tela e outro.

function matriz(tentativa: number) {
  return {
    tentativa,
    max: 4,
    largura: 21,
    modulos: Array.from({ length: 21 }, () => '0'.repeat(21)),
  };
}

function vistaWa(over: Record<string, unknown> = {}) {
  return {
    fase: 'aguardando_qr',
    codigo_falha: null,
    ativo: true,
    numero: '+55 11 99999-0000',
    estado: 'pendente',
    // A `Vista` real serializa os dois sempre (`&'static str` e `bool`).
    modo: 'proprio',
    qr_expirou: false,
    qr: matriz(1),
    ...over,
  };
}

test('reabrir a tela com pareamento em andamento redesenha o QR', async ({ page }) => {
  await comPicker(page, { setup_canais_whatsapp_estado: [vistaWa()] });

  await expect(page.getByTestId('canais-wa')).toBeVisible();
  await expect(page.getByTestId('canais-wa-status')).toContainText('1 de 4');
  await expect(page.getByTestId('canais-wa-qr')).toBeVisible();
  await expect(page.getByTestId('btn-canais-wa-cancelar')).toBeVisible();
});

test('iniciar manda numero e modo escolhido, sem confirmoExterno', async ({ page }) => {
  await comPicker(page, {
    setup_canais_whatsapp_estado: [null],
    setup_canais_whatsapp_iniciar: [vistaWa({ qr: matriz(2), modo: 'dedicado' })],
  });

  await page.getByTestId('canais-wa-numero').fill('+55 11 98888-7777');
  await page.getByTestId('canais-wa-modo').selectOption('dedicado');
  await page.getByTestId('btn-canais-wa-iniciar').click();

  await expect(page.getByTestId('canais-wa-status')).toContainText('2 de 4');
  await expect(page.getByTestId('canais-wa-qr')).toBeVisible();
  const invokes = await page.evaluate(
    () => (window as unknown as { __invokes: Array<{ cmd: string; args: unknown }> }).__invokes,
  );
  const chamada = invokes.filter((i) => i.cmd === 'setup_canais_whatsapp_iniciar');
  expect(chamada).toHaveLength(1);
  expect(chamada[0].args).toEqual({
    numero: '+55 11 98888-7777',
    modo: 'dedicado',
  });
});

test('sem modo escolhido a tela nao inicia o pareamento', async ({ page }) => {
  await comPicker(page, { setup_canais_whatsapp_estado: [null] });

  await page.getByTestId('canais-wa-numero').fill('+55 11 98888-7777');
  await expect(page.getByTestId('canais-wa-modo')).toHaveValue('');
  await page.getByTestId('btn-canais-wa-iniciar').click();

  await expect(page.getByTestId('canais-wa-erro')).toBeVisible();
  await expect(page.getByTestId('canais-wa-erro')).toContainText('próprio');
  const invokes = await page.evaluate(
    () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
  );
  expect(invokes.filter((i) => i.cmd === 'setup_canais_whatsapp_iniciar')).toHaveLength(0);
});

test('reabrir devolve o modo do vinculo ao seletor', async ({ page }) => {
  await comPicker(page, { setup_canais_whatsapp_estado: [vistaWa({ modo: 'proprio' })] });

  await expect(page.getByTestId('canais-wa')).toBeVisible();
  await expect(page.getByTestId('canais-wa-modo')).toHaveValue('proprio');
});

test('QR que substitui um expirado avisa na tela, e o aviso some no QR seguinte', async ({ page }) => {
  await comPicker(page, { setup_canais_whatsapp_estado: [vistaWa()] });
  await expect(page.getByTestId('canais-wa-status')).toContainText('1 de 4');
  await expect(page.getByTestId('canais-wa-status')).not.toContainText('expirou');

  await page.evaluate((v) => {
    (window as unknown as { __emit: (n: string, p: unknown) => void }).__emit(
      'setup://wa-estado',
      v,
    );
  }, vistaWa({ qr: matriz(2), qr_expirou: true }));
  await expect(page.getByTestId('canais-wa-status')).toContainText('2 de 4');
  await expect(page.getByTestId('canais-wa-status')).toContainText('expirou');

  await page.evaluate((v) => {
    (window as unknown as { __emit: (n: string, p: unknown) => void }).__emit(
      'setup://wa-estado',
      v,
    );
  }, vistaWa({ qr: matriz(3), qr_expirou: false }));
  await expect(page.getByTestId('canais-wa-status')).toContainText('3 de 4');
  await expect(page.getByTestId('canais-wa-status')).not.toContainText('expirou');
});

test('QR novo do sidecar redesenha a matriz sem reiniciar a tela', async ({ page }) => {
  await comPicker(page, { setup_canais_whatsapp_estado: [vistaWa()] });

  await page.evaluate((v) => {
    (window as unknown as { __emit: (n: string, p: unknown) => void }).__emit(
      'setup://wa-estado',
      v,
    );
  }, vistaWa({ qr: matriz(3) }));

  await expect(page.getByTestId('canais-wa-status')).toContainText('3 de 4');
  await expect(page.getByTestId('canais-wa-qr')).toBeVisible();
});

test('falha no pareamento mostra o codigo e permite reconectar', async ({ page }) => {
  await comPicker(page, { setup_canais_whatsapp_estado: [vistaWa()] });

  await page.evaluate((v) => {
    (window as unknown as { __emit: (n: string, p: unknown) => void }).__emit(
      'setup://wa-estado',
      v,
    );
  }, vistaWa({ fase: 'falhou', codigo_falha: 'session_timeout', ativo: false, qr: null }));

  await expect(page.getByTestId('canais-wa-erro')).toBeVisible();
  await expect(page.getByTestId('canais-wa-erro')).toContainText('session_timeout');
  await expect(page.getByTestId('canais-wa-qr')).toBeHidden();
  await expect(page.getByTestId('btn-canais-wa-iniciar')).toBeEnabled();
  await expect(page.getByTestId('btn-canais-wa-iniciar')).toHaveText('Reconectar');
});

test('cancelar limpa o QR e diz que foi cancelado, nao que esta conectando', async ({ page }) => {
  // O payload e o que `Vinculo::cancelar` devolve de verdade: `ativo` cai e o
  // QR some, mas a fase fica como estava e NAO ha codigo de cancelamento.
  await comPicker(page, {
    setup_canais_whatsapp_estado: [vistaWa()],
    setup_canais_whatsapp_cancelar: [vistaWa({ ativo: false, qr: null })],
  });

  await expect(page.getByTestId('canais-wa-qr')).toBeVisible();
  await page.getByTestId('btn-canais-wa-cancelar').click();

  await expect(page.getByTestId('canais-wa-qr')).toBeHidden();
  await expect(page.getByTestId('canais-wa-status')).toHaveText('Pareamento cancelado.');
  await expect(page.getByTestId('btn-canais-wa-cancelar')).toBeHidden();
  await expect(page.getByTestId('btn-canais-wa-iniciar')).toHaveText('Iniciar pareamento');
  await expect(page.getByTestId('canais-wa-erro')).toBeHidden();
  const invokes = await page.evaluate(
    () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
  );
  expect(invokes.filter((i) => i.cmd === 'setup_canais_whatsapp_cancelar')).toHaveLength(1);
});

test('fim do processo faz a tela reler o estado da casca, sem inventar', async ({ page }) => {
  // A segunda leitura e o que a casca diz depois do fim: nada rodando.
  await comPicker(page, {
    setup_canais_whatsapp_estado: [vistaWa(), vistaWa({ ativo: false, qr: null })],
  });
  await expect(page.getByTestId('canais-wa-qr')).toBeVisible();

  await page.evaluate(() => {
    (window as unknown as { __emit: (n: string, p: unknown) => void }).__emit('setup://wa-fim', {
      code: 1,
    });
  });

  await expect(page.getByTestId('canais-wa-qr')).toBeHidden();
  await expect(page.getByTestId('btn-canais-wa-cancelar')).toBeHidden();
  await expect(page.getByTestId('canais-wa-status')).toContainText('parou sem concluir');
  await expect(page.getByTestId('canais-wa-status')).not.toContainText('cancelado');
});

test('fim do processo ANTERIOR nao derruba o pareamento novo que ja roda', async ({ page }) => {
  // Reiniciar mata o processo antigo; o `wa-fim` dele chega depois, com o
  // novo vivo. A casca segue dizendo `ativo: true`, e a tela acredita nela.
  await comPicker(page, {
    setup_canais_whatsapp_estado: [null, vistaWa({ qr: matriz(1) })],
    setup_canais_whatsapp_iniciar: [vistaWa({ fase: 'conectando', qr: null })],
  });

  await page.getByTestId('canais-wa-numero').fill('+55 11 98888-7777');
  await page.getByTestId('canais-wa-modo').selectOption('proprio');
  await page.getByTestId('btn-canais-wa-iniciar').click();
  await expect(page.getByTestId('canais-wa-status')).toHaveText('Conectando ao WhatsApp…');

  await page.evaluate(() => {
    (window as unknown as { __emit: (n: string, p: unknown) => void }).__emit('setup://wa-fim', {
      code: 137,
    });
  });

  await expect(page.getByTestId('canais-wa-status')).toContainText('1 de 4');
  await expect(page.getByTestId('canais-wa-qr')).toBeVisible();
  await expect(page.getByTestId('btn-canais-wa-cancelar')).toBeVisible();
  await expect(page.getByTestId('canais-wa-status')).not.toContainText('parou');
});

test('fim do processo depois de concluir nao desfaz o conectado', async ({ page }) => {
  const conectado = vistaWa({ fase: 'concluido', ativo: false, qr: null, estado: 'conectado' });
  await comPicker(page, { setup_canais_whatsapp_estado: [conectado, conectado] });
  await expect(page.getByTestId('canais-wa-status')).toHaveText('WhatsApp conectado');

  await page.evaluate(() => {
    (window as unknown as { __emit: (n: string, p: unknown) => void }).__emit('setup://wa-fim', {
      code: 0,
    });
  });
  await expect(page.getByTestId('canais-wa-status')).toHaveText('WhatsApp conectado');
});

/** Modulos com marcadores pretos: a `matriz()` de teste e toda '0' e deixa o
 * canvas branco mesmo quando o QR foi desenhado — inutil para provar pixel. */
function matrizComMarcas(tentativa: number) {
  return {
    tentativa,
    max: 4,
    largura: 21,
    modulos: Array.from({ length: 21 }, (_, y) =>
      Array.from({ length: 21 }, (_, x) => (x === y || x === y + 1 ? '1' : '0')).join(''),
    ),
  };
}

/** Pixels nao brancos do canvas do QR: o material transitorio desenhado. */
async function pixelsDoQr(page: Page) {
  return page.evaluate(() => {
    const canvas = document.getElementById('canais-wa-qr') as HTMLCanvasElement;
    const ctx = canvas.getContext('2d')!;
    const { data } = ctx.getImageData(0, 0, canvas.width, canvas.height);
    let escuros = 0;
    for (let i = 0; i < data.length; i += 4) {
      // Fundo e branco opaco; qualquer pixel escuro e modulo desenhado.
      if (data[i + 3] !== 0 && data[i] < 128) escuros += 1;
    }
    return escuros;
  });
}

test('QR que saiu da tela nao deixa a matriz desenhada no canvas', async ({ page }) => {
  await comPicker(page, {
    setup_canais_whatsapp_estado: [vistaWa({ qr: matrizComMarcas(1) })],
  });
  await expect(page.getByTestId('canais-wa-qr')).toBeVisible();
  expect(await pixelsDoQr(page)).toBeGreaterThan(0);

  // O pareamento conclui: a vista deixa de trazer QR e o canvas some da tela.
  await page.evaluate((v) => {
    (window as unknown as { __emit: (n: string, p: unknown) => void }).__emit(
      'setup://wa-estado',
      v,
    );
  }, vistaWa({ fase: 'concluido', ativo: false, qr: null, estado: 'conectado' }));

  await expect(page.getByTestId('canais-wa-qr')).toBeHidden();
  await expect(page.getByTestId('canais-wa-status')).toHaveText('WhatsApp conectado');
  // Material transitorio usado: nao pode ficar legivel no DOM depois do uso.
  expect(await pixelsDoQr(page)).toBe(0);
});

test('cancelar um novo pareamento nao apaga o vinculo que ja existia', async ({ page }) => {
  // `Vinculo::cancelar` preserva o vinculo concluido: `estado` segue
  // `conectado` mesmo com a fase de volta a `conectando`.
  await comPicker(page, {
    setup_canais_whatsapp_estado: [vistaWa({ fase: 'conectando', qr: null, estado: 'conectado' })],
    setup_canais_whatsapp_cancelar: [
      vistaWa({ fase: 'conectando', ativo: false, qr: null, estado: 'conectado' }),
    ],
  });
  await page.getByTestId('btn-canais-wa-cancelar').click();
  await expect(page.getByTestId('canais-wa-status')).toHaveText('WhatsApp conectado');
});

test('QR novo nao desfaz o modo que a pessoa acabou de trocar no seletor', async ({ page }) => {
  await comPicker(page, { setup_canais_whatsapp_estado: [vistaWa({ modo: 'proprio' })] });
  await expect(page.getByTestId('canais-wa-modo')).toHaveValue('proprio');

  await page.getByTestId('canais-wa-modo').selectOption('dedicado');
  await page.evaluate((v) => {
    (window as unknown as { __emit: (n: string, p: unknown) => void }).__emit(
      'setup://wa-estado',
      v,
    );
  }, vistaWa({ qr: matriz(2), modo: 'proprio' }));

  await expect(page.getByTestId('canais-wa-status')).toContainText('2 de 4');
  await expect(page.getByTestId('canais-wa-modo')).toHaveValue('dedicado');
});

test('autenticado ainda nao e conectado: o vinculo so vale no concluido', async ({ page }) => {
  await comPicker(page, {
    setup_canais_whatsapp_estado: [vistaWa({ fase: 'autenticado', qr: null })],
  });
  await expect(page.getByTestId('canais-wa-status')).toHaveText('Conectando ao WhatsApp…');
});

test('trocar de idioma repinta o erro do WhatsApp em vez de apaga-lo', async ({ page }) => {
  await comPicker(page, { setup_canais_whatsapp_estado: [null] });

  await page.getByTestId('btn-canais-wa-iniciar').click();
  await expect(page.getByTestId('canais-wa-erro')).toHaveText(
    'Informe o número do WhatsApp antes de parear.',
  );

  await page.getByTestId('setup-idioma').selectOption('en');
  await expect(page.getByTestId('canais-wa-erro')).toBeVisible();
  await expect(page.getByTestId('canais-wa-erro')).toHaveText(
    'Enter the WhatsApp number before pairing.',
  );
});

test.describe('#2092 — teste de conversa na tela', () => {
  const ID = 'garra-setup-0123456789abcdef0123456789abcdef';

  function checkpointComTesteValidado(estado = 'validado') {
    return {
      versao: 1,
      intencao: 'instalar',
      etapas: { teste_conversa: estado },
      concluido: false,
      versao_programa: '0.6.0',
    };
  }

  test('iniciar o teste mostra o identificador do convite e habilita a validacao', async ({ page }) => {
    await comPicker(page, {
      setup_conversa_convidar: [{ id: ID, emitido_em: 1765000000 }],
    });

    await expect(page.getByTestId('btn-teste-validar')).toBeDisabled();

    await page.getByTestId('btn-teste-convidar').click();

    await expect(page.getByTestId('teste-convite')).toBeVisible();
    await expect(page.getByTestId('teste-mensagem')).toHaveText(ID);
    await expect(page.getByTestId('btn-teste-convidar')).toBeEnabled();
    await expect(page.getByTestId('btn-teste-validar')).toBeEnabled();
    await expect(page.getByTestId('teste-erro')).toBeHidden();

    const invokes = await page.evaluate(
      () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
    );
    expect(invokes.filter((i) => i.cmd === 'setup_conversa_convidar')).toHaveLength(1);
    // O identificador aparece UMA vez: a tela nao o repete em outro rotulo.
    const corpo = await page.locator('body').innerText();
    expect(corpo.split(ID).length - 1).toBe(1);
  });

  test('falha ao emitir o convite pede nova tentativa e mantem a validacao desabilitada', async ({ page }) => {
    await comPicker(page, {
      setup_conversa_convidar: [
        { __rejeitar: 'o Setup nao escolheu canal externo; use o chat do app' },
      ],
    });

    await page.getByTestId('btn-teste-convidar').click();

    await expect(page.getByTestId('teste-erro')).toBeVisible();
    await expect(page.getByTestId('teste-erro')).toContainText('canal externo');
    await expect(page.getByTestId('btn-teste-convidar')).toBeEnabled();
    await expect(page.getByTestId('btn-teste-validar')).toBeDisabled();
    await expect(page.getByTestId('teste-convite')).toBeHidden();
  });

  test('conversa validada mostra o canal provado e a etapa do checkpoint', async ({ page }) => {
    await comPicker(page, {
      setup_conversa_convidar: [{ id: ID, emitido_em: 1765000000 }],
      setup_conversa_validar: [
        { canal: 'whatsapp', checkpoint: checkpointComTesteValidado() },
      ],
    });

    await page.getByTestId('btn-teste-convidar').click();
    await page.getByTestId('btn-teste-validar').click();

    await expect(page.getByTestId('teste-resultado')).toBeVisible();
    await expect(page.getByTestId('teste-canal')).toHaveText('WhatsApp');
    await expect(page.getByTestId('teste-etapa')).toHaveText('Teste de conversa validado');
    await expect(page.getByTestId('teste-erro')).toBeHidden();
    await expect(page.getByTestId('btn-teste-validar')).toBeEnabled();

    const invokes = await page.evaluate(
      () => (window as unknown as { __invokes: Array<{ cmd: string; args: unknown }> }).__invokes,
    );
    // Nenhum fato vem da tela: o invoke de validar nao carrega chat nem desfecho.
    const validar = invokes.filter((i) => i.cmd === 'setup_conversa_validar');
    expect(validar).toHaveLength(1);
    expect(validar[0].args).toBeUndefined();
    expect(invokes.filter((i) => i.cmd === 'setup_conversa_convidar')).toHaveLength(1);
  });

  test('recusa do teste mostra o motivo e nao finge aprovacao', async ({ page }) => {
    await comPicker(page, {
      setup_conversa_convidar: [{ id: ID, emitido_em: 1765000000 }],
      setup_conversa_validar: [
        { __rejeitar: 'teste de conversa nao provado: canal da resposta nao confere' },
      ],
    });

    await page.getByTestId('btn-teste-convidar').click();
    await page.getByTestId('btn-teste-validar').click();

    await expect(page.getByTestId('teste-erro')).toBeVisible();
    await expect(page.getByTestId('teste-erro')).toContainText('nao confere');
    await expect(page.getByTestId('teste-resultado')).toBeHidden();
    await expect(page.getByTestId('btn-teste-validar')).toBeEnabled();
    const corpo = await page.locator('body').innerText();
    expect(corpo).not.toContain('Teste de conversa validado');
  });

  test('resposta sem a etapa validada no checkpoint nao aparece como aprovacao', async ({ page }) => {
    await comPicker(page, {
      setup_conversa_convidar: [{ id: ID, emitido_em: 1765000000 }],
      setup_conversa_validar: [
        { canal: 'whatsapp', checkpoint: checkpointComTesteValidado('falhou') },
      ],
    });

    await page.getByTestId('btn-teste-convidar').click();
    await page.getByTestId('btn-teste-validar').click();

    await expect(page.getByTestId('teste-erro')).toBeVisible();
    await expect(page.getByTestId('teste-erro')).toContainText('não está validada');
    await expect(page.getByTestId('teste-resultado')).toBeHidden();
    const corpo = await page.locator('body').innerText();
    expect(corpo).not.toContain('Teste de conversa validado');
  });

  test('durante a validacao os botoes ficam desabilitados e o status visivel', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.addInitScript(
      (cfg: unknown) => {
        (window as unknown as { __cfg: unknown }).__cfg = cfg;
      },
      {
        delayMs: 1200,
        porComando: {
          setup_conversa_convidar: [{ id: ID, emitido_em: 1765000000 }],
          setup_conversa_validar: [
            { canal: 'telegram', checkpoint: checkpointComTesteValidado() },
          ],
        },
      },
    );
    await page.goto(PAGE_URL);

    await page.getByTestId('btn-teste-convidar').click();
    await expect(page.getByTestId('teste-convite')).toBeVisible();

    await page.getByTestId('btn-teste-validar').click();
    await expect(page.getByTestId('teste-status')).toBeVisible();
    await expect(page.getByTestId('btn-teste-validar')).toBeDisabled();
    await expect(page.getByTestId('btn-teste-convidar')).toBeDisabled();

    await expect(page.getByTestId('teste-canal')).toHaveText('Telegram');
    await expect(page.getByTestId('teste-status')).toBeHidden();
    await expect(page.getByTestId('btn-teste-convidar')).toBeEnabled();
  });
});

test.describe('#2087 — credencial protegida na tela (S04)', () => {
  async function comCredencial(page: Page, vistas: unknown[], delayMs = 0) {
    await instalarTauriFalso(page);
    await page.addInitScript(
      ([v, d]) => {
        (window as unknown as { __cfg: unknown }).__cfg = {
          porComando: { setup_credenciais_estado: v },
          delayMs: d,
        };
      },
      [vistas, delayMs] as [unknown[], number],
    );
    await page.goto(PAGE_URL);
  }

  test('chaveiro trancado nunca aparece como credencial guardada', async ({ page }) => {
    await comCredencial(page, [
      {
        estado: 'bloqueado',
        codigo: 'cofre_bloqueado',
        mensagem: 'O chaveiro do sistema está trancado. Desbloqueie para o Garra guardar e usar a credencial.',
        acao: 'desbloquear_grafico',
        acao_codigo: 'desbloquear_grafico',
        coletar_valor: false,
      },
    ]);

    await expect(page.getByTestId('credenciais-valor')).toHaveText('Chaveiro trancado');
    await expect(page.getByTestId('credenciais-mensagem')).toContainText('trancado');
    await expect(page.getByTestId('credenciais-coletar')).toBeHidden();

    const secao = await page.getByTestId('credenciais-card').innerText();
    expect(secao).not.toContain('Credencial guardada');
  });

  test('credencial guardada mostra estado pronto, sem pedir valor de volta', async ({ page }) => {
    await comCredencial(page, [
      {
        estado: 'configurado',
        codigo: 'credencial_configurada',
        mensagem: 'Credencial guardada no chaveiro do sistema e pronta para uso.',
        acao: 'nenhuma',
        acao_codigo: 'nenhuma',
        coletar_valor: false,
      },
    ]);

    await expect(page.getByTestId('credenciais-valor')).toHaveText('Credencial guardada');
    await expect(page.getByTestId('credenciais-coletar')).toBeHidden();
    await expect(page.getByTestId('credenciais-erro')).toBeHidden();
  });

  test('credencial ilegível pede novo login e não vira “sem credencial”', async ({ page }) => {
    await comCredencial(page, [
      {
        estado: 'nao_configurado',
        codigo: 'credencial_ilegivel',
        mensagem: 'Há uma credencial gravada que esta versão do Garra não consegue ler.',
        acao: 'reautenticar',
        acao_codigo: 'reautenticar',
        coletar_valor: true,
      },
    ]);

    await expect(page.getByTestId('credenciais-valor')).toHaveText('Credencial ilegível');
    await expect(page.getByTestId('credenciais-coletar')).toBeVisible();

    const secao = await page.getByTestId('credenciais-card').innerText();
    expect(secao).not.toContain('Sem credencial');
  });

  test('falha do comando vira erro acionável e a nova tentativa renderiza', async ({ page }) => {
    await comCredencial(page, [
      { __rejeitar: 'cofre indisponível' },
      {
        estado: 'nao_configurado',
        codigo: 'credencial_nao_configurada',
        mensagem: 'Ainda não há credencial guardada.',
        acao: 'configurar',
        acao_codigo: 'configurar',
        coletar_valor: true,
      },
    ]);

    await expect(page.getByTestId('credenciais-erro')).toBeVisible();
    await expect(page.getByTestId('credenciais-erro')).toContainText('cofre indisponível');
    await expect(page.getByTestId('btn-credenciais-atualizar')).toBeEnabled();

    await page.getByTestId('btn-credenciais-atualizar').click();

    await expect(page.getByTestId('credenciais-valor')).toHaveText('Sem credencial');
    await expect(page.getByTestId('credenciais-erro')).toBeHidden();
  });

  test('trocar de idioma repinta o estado da credencial', async ({ page }) => {
    await comCredencial(page, [
      {
        estado: 'configurado',
        codigo: 'credencial_configurada',
        mensagem: 'Credencial guardada.',
        acao: 'nenhuma',
        acao_codigo: 'nenhuma',
        coletar_valor: false,
      },
    ]);

    await expect(page.getByTestId('credenciais-valor')).toHaveText('Credencial guardada');

    await page.getByTestId('setup-idioma').selectOption('en');
    await expect(page.getByTestId('credenciais-valor')).toHaveText('Credential stored');
    await expect(page.getByTestId('btn-credenciais-atualizar')).toHaveText('Read credential state');
  });

  // Alternativa criptografada própria (#2087, S04-j): o campo de senha só
  // existe onde ele abre o cofre — nunca no chaveiro do SO, nunca com a senha
  // ficando na tela depois de um envio.
  const VISTA_ALTERNATIVA_BLOQUEADA = {
    estado: 'bloqueado',
    codigo: 'cofre_bloqueado',
    mensagem: 'O cofre criptografado próprio está trancado.',
    acao: 'desbloquear_grafico',
    acao_codigo: 'desbloquear_grafico',
    coletar_valor: false,
    alternativa: true,
  };

  test('cofre próprio bloqueado pede a senha; chaveiro do SO não', async ({ page }) => {
    await comCredencial(page, [
      VISTA_ALTERNATIVA_BLOQUEADA,
      { ...VISTA_ALTERNATIVA_BLOQUEADA, alternativa: false },
    ]);

    await expect(page.getByTestId('credenciais-alternativa')).toBeVisible();
    await expect(page.getByTestId('btn-credenciais-desbloquear')).toBeVisible();

    // Mesmo estado, cofre do sistema: o desbloqueio é o diálogo do chaveiro.
    await page.getByTestId('btn-credenciais-atualizar').click();
    await expect(page.getByTestId('credenciais-valor')).toHaveText('Chaveiro trancado');
    await expect(page.getByTestId('credenciais-alternativa')).toBeHidden();
    await expect(page.getByTestId('btn-credenciais-desbloquear')).toBeHidden();
  });

  test('senha vazia não chega à casca', async ({ page }) => {
    await comCredencial(page, [VISTA_ALTERNATIVA_BLOQUEADA]);

    await page.getByTestId('btn-credenciais-desbloquear').click();

    await expect(page.getByTestId('credenciais-alternativa-erro')).toBeVisible();
    await expect(page.getByTestId('credenciais-alternativa-erro')).toHaveText(
      'Digite a senha do cofre.',
    );
    const chamadas = await page.evaluate(
      () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
    );
    expect(chamadas.filter((c) => c.cmd === 'setup_credenciais_desbloquear')).toHaveLength(0);
  });

  test('senha correta abre o cofre e o campo volta vazio', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.addInitScript(
      ([vistaInicial, vistaDepois]) => {
        (window as unknown as { __cfg: unknown }).__cfg = {
          porComando: {
            setup_credenciais_estado: [vistaInicial],
            setup_credenciais_desbloquear: [vistaDepois],
          },
          delayMs: 0,
        };
      },
      [
        VISTA_ALTERNATIVA_BLOQUEADA,
        {
          estado: 'nao_configurado',
          codigo: 'credencial_nao_configurada',
          mensagem: 'Cofre aberto; informe a credencial.',
          acao: 'configurar',
          acao_codigo: 'configurar',
          coletar_valor: true,
          alternativa: true,
        },
      ],
    );
    await page.goto(PAGE_URL);

    await page.getByTestId('credenciais-senha').fill('senha-de-teste-123');
    await page.getByTestId('btn-credenciais-desbloquear').click();

    await expect(page.getByTestId('credenciais-valor')).toHaveText('Sem credencial');
    await expect(page.getByTestId('credenciais-senha')).toHaveValue('');
    await expect(page.getByTestId('credenciais-alternativa-erro')).toBeHidden();

    const chamada = await page.evaluate(() => {
      const inv = (window as unknown as { __invokes: Array<{ cmd: string; args: unknown }> })
        .__invokes;
      return inv.find((c) => c.cmd === 'setup_credenciais_desbloquear');
    });
    expect(chamada?.args).toEqual({ senha: 'senha-de-teste-123' });
  });

  test('senha errada mostra recusa, mantém o cofre trancado e limpa o campo', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.addInitScript(
      (vistaInicial) => {
        (window as unknown as { __cfg: unknown }).__cfg = {
          porComando: {
            setup_credenciais_estado: [vistaInicial],
            setup_credenciais_desbloquear: [{ __rejeitarCom: 'senha_incorreta' }],
          },
          delayMs: 0,
        };
      },
      VISTA_ALTERNATIVA_BLOQUEADA,
    );
    await page.goto(PAGE_URL);

    await page.getByTestId('credenciais-senha').fill('errada');
    await page.getByTestId('btn-credenciais-desbloquear').click();

    await expect(page.getByTestId('credenciais-alternativa-erro')).toBeVisible();
    await expect(page.getByTestId('credenciais-alternativa-erro')).toContainText('Senha incorreta');
    await expect(page.getByTestId('credenciais-valor')).toHaveText('Chaveiro trancado');
    await expect(page.getByTestId('credenciais-senha')).toHaveValue('');
    await expect(page.getByTestId('btn-credenciais-desbloquear')).toBeEnabled();
  });

  test('diretório do cofre não restrito recusa com motivo e segue trancado', async ({ page }) => {
    await instalarTauriFalso(page);
    await page.addInitScript(
      (vistaInicial) => {
        (window as unknown as { __cfg: unknown }).__cfg = {
          porComando: {
            setup_credenciais_estado: [vistaInicial],
            setup_credenciais_desbloquear: [{ __rejeitarCom: 'diretorio_invalido' }],
          },
          delayMs: 0,
        };
      },
      VISTA_ALTERNATIVA_BLOQUEADA,
    );
    await page.goto(PAGE_URL);

    await page.getByTestId('credenciais-senha').fill('senha-de-teste-123');
    await page.getByTestId('btn-credenciais-desbloquear').click();

    // Código desconhecido não pode virar "senha errada": o motivo real aparece.
    await expect(page.getByTestId('credenciais-alternativa-erro')).toBeVisible();
    await expect(page.getByTestId('credenciais-alternativa-erro')).toContainText('diretório');
    await expect(page.getByTestId('credenciais-alternativa-erro')).not.toContainText(
      'Senha incorreta',
    );
    await expect(page.getByTestId('credenciais-valor')).toHaveText('Chaveiro trancado');
    await expect(page.getByTestId('btn-credenciais-desbloquear')).toBeEnabled();
  });
});

test.describe('#2087 S04-n — migração do config.yml legado no início', () => {
  async function comMigracao(page: Page, respostas: unknown[]) {
    await instalarTauriFalso(page);
    await page.addInitScript(
      (fila) => {
        (window as unknown as { __cfg: unknown }).__cfg = {
          porComando: { setup_credenciais_migrar_legado: fila },
        };
      },
      respostas,
    );
    await page.goto(PAGE_URL);
  }

  test('a tela importa o legado uma vez ao abrir, sem clique e sem segredo', async ({
    page,
  }) => {
    await comMigracao(page, [
      { estado: 'migrado', gravados: ['openrouter', 'anthropic'], ja_presentes: ['ollama'] },
    ]);

    await expect(page.getByTestId('credenciais-migracao')).toBeVisible();
    await expect(page.getByTestId('credenciais-migracao-valor')).toContainText('2 chave');
    await expect(page.getByTestId('credenciais-migracao-chaves')).toContainText('openrouter');
    await expect(page.getByTestId('credenciais-migracao-chaves')).toContainText('anthropic');
    await expect(page.getByTestId('credenciais-migracao-detalhe')).toContainText('ollama');
    await expect(page.getByTestId('credenciais-migracao-erro')).toBeHidden();

    const chamadas = await page.evaluate(
      () =>
        (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes.filter(
          (c) => c.cmd === 'setup_credenciais_migrar_legado',
        ).length,
    );
    expect(chamadas).toBe(1);
    // Falso positivo se o texto listasse segredo: a vista só tem provedores.
    const secao = await page.getByTestId('credenciais-migracao').innerText();
    expect(secao).not.toContain('sk-');
  });

  test('sem legado não vira aviso nem afirma importação', async ({ page }) => {
    await comMigracao(page, [{ estado: 'sem_legado' }]);

    await expect(page.getByTestId('credenciais-migracao')).toBeHidden();
    await expect(page.getByTestId('credenciais-migracao-erro')).toBeHidden();
    const chamadas = await page.evaluate(
      () =>
        (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes.filter(
          (c) => c.cmd === 'setup_credenciais_migrar_legado',
        ).length,
    );
    expect(chamadas).toBe(1);
  });

  test('falha mostra motivo acionável e nova tentativa importa de verdade', async ({
    page,
  }) => {
    await comMigracao(page, [
      { __rejeitarCom: 'cofre_bloqueado' },
      { estado: 'migrado', gravados: ['openrouter'], ja_presentes: [] },
    ]);

    await expect(page.getByTestId('credenciais-migracao-erro')).toBeVisible();
    await expect(page.getByTestId('credenciais-migracao-erro')).toContainText('cofre');
    await expect(page.getByTestId('credenciais-migracao')).toBeHidden();
    await expect(page.getByTestId('btn-credenciais-migrar')).toBeEnabled();

    await page.getByTestId('btn-credenciais-migrar').click();

    await expect(page.getByTestId('credenciais-migracao')).toBeVisible();
    await expect(page.getByTestId('credenciais-migracao-valor')).toContainText('1 chave');
    await expect(page.getByTestId('credenciais-migracao-erro')).toBeHidden();
    const chamadas = await page.evaluate(
      () =>
        (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes.filter(
          (c) => c.cmd === 'setup_credenciais_migrar_legado',
        ).length,
    );
    expect(chamadas).toBe(2);
  });

  test('o resultado da migração acompanha a troca de idioma', async ({ page }) => {
    await comMigracao(page, [
      { estado: 'migrado', gravados: ['openrouter'], ja_presentes: [] },
    ]);

    await expect(page.getByTestId('credenciais-migracao-valor')).toContainText('1 chave');
    await page.getByTestId('setup-idioma').selectOption('en');
    await expect(page.getByTestId('credenciais-migracao-valor')).toContainText('provider key');
    await expect(page.getByTestId('btn-credenciais-migrar')).toHaveText('Import again');
  });

  // #2087, S04-ad: o config.yml da pasta pode ser de OUTRA instalação (gateway
  // de fora, #1824). A tela diz isso e NÃO afirma importação — o core recusou
  // sem tocar no arquivo do outro Garra.
  test('config de outra instalação aparece como recusa, não como importação', async ({ page }) => {
    await comMigracao(page, [{ estado: 'config_alheia', versao: '0.5.1' }]);

    await expect(page.getByTestId('credenciais-migracao')).toBeVisible();
    await expect(page.getByTestId('credenciais-migracao-valor')).toContainText('outra instalação');
    await expect(page.getByTestId('credenciais-migracao-valor')).toContainText('0.5.1');
    await expect(page.getByTestId('credenciais-migracao-valor')).not.toContainText('importada');
    await expect(page.getByTestId('credenciais-migracao-chaves')).toBeHidden();
    await expect(page.getByTestId('credenciais-migracao-detalhe')).toBeHidden();
    await expect(page.getByTestId('btn-credenciais-migrar')).toBeHidden();
    const secao = await page.getByTestId('credenciais-migracao').innerText();
    expect(secao).not.toContain('sk-');
  });
});

// ---------------------------------------------------------------------------
// Plano antes do download (#2085, S02)
// ---------------------------------------------------------------------------

function vistaPlano(over: Record<string, unknown> = {}) {
  return {
    instalado_estimado: true,
    vista: {
      passos: [
        { etapa: 'baixar', elevacao: false, destrutivo: false,
          download_bytes: 40_000_000, disco_bytes: 40_000_000 },
        { etapa: 'verificar_artefato', elevacao: false, destrutivo: false,
          download_bytes: 0, disco_bytes: 0 },
        { etapa: 'instalar_pacote_nativo', elevacao: true, destrutivo: false,
          download_bytes: 0, disco_bytes: 120_000_000 },
      ],
      download_total: 40_000_000,
      disco_total: 160_000_000,
      espaco_necessario: 160_000_000,
      espaco_disponivel: 2_000_000_000,
      cabe: true,
      falta_bytes: 0,
      requer_elevacao: true,
      tem_passo_destrutivo: false,
      ...over,
    },
  };
}

async function comRespostaPlano(page: Page, resposta: unknown) {
  await instalarTauriFalso(page);
  await page.addInitScript(
    (r) => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: { setup_plano_vista: [r] },
      };
    },
    resposta,
  );
  await page.goto(PAGE_URL);
}

test('plano mostra passos, totais e estimativa antes de baixar', async ({ page }) => {
  await comRespostaPlano(page, vistaPlano());
  await expect(page.getByTestId('plano')).toBeHidden();
  await page.getByTestId('btn-plano').click();

  await expect(page.getByTestId('plano')).toBeVisible();
  const passos = page.getByTestId('plano-passos').locator('li');
  await expect(passos).toHaveCount(3);
  await expect(passos.nth(0)).toContainText('Baixar o artefato oficial');
  await expect(passos.nth(2)).toContainText('pede administrador');
  await expect(page.getByTestId('plano-totais')).toContainText('Download');
  await expect(page.getByTestId('plano-totais')).toContainText('pico com backup');
  // O custo instalado de um pacote e estimativa: a tela precisa dizer isso.
  await expect(page.getByTestId('plano-estimado')).toBeVisible();
  await expect(page.getByTestId('plano-espaco')).toContainText('Cabe');
  await expect(page.getByTestId('plano-falta')).toBeHidden();
  await expect(page.getByTestId('plano-erro')).toBeHidden();
  await expect(page.getByTestId('btn-plano')).toBeEnabled();

  const invokes = await page.evaluate(
    () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
  );
  expect(invokes.filter((i) => i.cmd === 'setup_plano_vista')).toHaveLength(1);
});

test('plano que nao cabe diz quanto falta em vez de so recusar', async ({ page }) => {
  await comRespostaPlano(page, vistaPlano({ cabe: false, falta_bytes: 60_000_000 }));
  await page.getByTestId('btn-plano').click();

  await expect(page.getByTestId('card-plano-espaco')).toHaveClass(/estado-insuficiente/);
  await expect(page.getByTestId('card-plano-falta')).toBeVisible();
  await expect(page.getByTestId('plano-falta')).toContainText('Faltam');
  await expect(page.getByTestId('plano-falta')).toContainText('MB');
  // Nada de download: o plano e so leitura, e a acao de baixar segue visivel.
  await expect(page.getByTestId('btn-download-resolver')).toBeVisible();
});

test('medida AppImage nao aparece rotulada como estimativa', async ({ page }) => {
  await comRespostaPlano(page, { ...vistaPlano(), instalado_estimado: false });
  await page.getByTestId('btn-plano').click();

  await expect(page.getByTestId('plano')).toBeVisible();
  await expect(page.getByTestId('plano-estimado')).toBeHidden();
});

test('falha ao montar o plano mostra mensagem acionavel e permite nova tentativa', async ({ page }) => {
  await instalarTauriFalso(page);
  await page.addInitScript(
    (fila) => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: { setup_plano_vista: fila },
      };
    },
    [
      { __rejeitar: 'nao foi possivel medir o espaco livre do destino' },
      vistaPlano(),
    ] as unknown[],
  );
  await page.goto(PAGE_URL);

  await page.getByTestId('btn-plano').click();
  await expect(page.getByTestId('plano-erro')).toBeVisible();
  await expect(page.getByTestId('plano-erro')).toContainText('espaco livre');
  await expect(page.getByTestId('plano')).toBeHidden();
  await expect(page.getByTestId('btn-plano')).toBeEnabled();

  await page.getByTestId('btn-plano').click();
  await expect(page.getByTestId('plano')).toBeVisible();
  await expect(page.getByTestId('plano-erro')).toBeHidden();

  const invokes = await page.evaluate(
    () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
  );
  expect(invokes.filter((i) => i.cmd === 'setup_plano_vista')).toHaveLength(2);
});

/**
 * Vista da execução do download (#2085, S02) — a tela desenha fase, falta e
 * botões a partir da vista que o Rust deriva do `Download` real, não de uma
 * conta própria sobre o progresso. Retomar só aparece quando o core diz que há
 * parcial de fato, e a retomada repete o mesmo pedido (o transporte decide o
 * byte de início).
 */
function vistaExecucao(extra: Record<string, unknown>) {
  return {
    fase: 'baixando',
    baixado: 600,
    total: 2000,
    falta_bytes: 1400,
    percentual: 30,
    pode_cancelar: true,
    pode_retomar: false,
    pode_reiniciar: false,
    retomada_de: null,
    verificacao_pendente: false,
    recuperacao: null,
    ...extra,
  };
}

test('vista da execucao dirige fase, falta, barra e botoes', async ({ page }) => {
  await instalarTauriComDownloadControlado(page);
  await page.goto(PAGE_URL);

  await expect(page.getByTestId('download-fase')).toBeHidden();
  await page.evaluate(() => {
    (window as unknown as { setupDownloadIniciar: (p: unknown) => void }).setupDownloadIniciar({
      url: 'https://github.com/michelbr84/GarraRUST/releases/download/v0.6.0/garraia-linux-x86_64',
      parcial: '/tmp/garraia.part',
      destino: '/tmp/garraia',
      total: 2000,
    });
  });

  await page.evaluate((vista) => {
    const w = window as unknown as { __ev: Record<string, (e: unknown) => void> };
    w.__ev['setup://download-vista']({ payload: vista });
  }, vistaExecucao({}));

  await expect(page.getByTestId('download-fase')).toBeVisible();
  await expect(page.getByTestId('download-fase')).toContainText('Baixando');
  await expect(page.getByTestId('download-falta')).toContainText('1.4 kB');
  await expect(page.getByTestId('download-barra')).toHaveJSProperty('value', 30);
  await expect(page.getByTestId('btn-download-cancelar')).toBeVisible();
  await expect(page.getByTestId('btn-download-retomar')).toBeHidden();

  // Todos os bytes chegaram: a vista diz que falta verificar, nunca "pronto".
  await page.evaluate((vista) => {
    const w = window as unknown as { __ev: Record<string, (e: unknown) => void> };
    w.__ev['setup://download-vista']({
      payload: vista,
    });
  }, vistaExecucao({
    fase: 'verificando',
    baixado: 2000,
    falta_bytes: 0,
    percentual: 100,
    pode_cancelar: false,
    verificacao_pendente: true,
  }));

  await expect(page.getByTestId('download-fase')).toContainText('Verificando');
  await expect(page.getByTestId('download-falta')).toContainText('integridade');
  await expect(page.getByTestId('btn-download-cancelar')).toBeHidden();
});

test('falha com parcial oferece retomar e repete o mesmo pedido', async ({ page }) => {
  await instalarTauriComDownloadControlado(page);
  await page.goto(PAGE_URL);

  const pedido = {
    url: 'https://github.com/michelbr84/GarraRUST/releases/download/v0.6.0/garraia-linux-x86_64',
    parcial: '/tmp/garraia.part',
    destino: '/tmp/garraia',
    total: 2000,
  };
  await page.evaluate((p) => {
    (window as unknown as { setupDownloadIniciar: (p: unknown) => void }).setupDownloadIniciar(p);
  }, pedido);

  await page.evaluate((vista) => {
    const w = window as unknown as { __ev: Record<string, (e: unknown) => void> };
    w.__ev['setup://download-vista']({ payload: vista });
  }, vistaExecucao({
    fase: 'falhou',
    pode_cancelar: false,
    pode_retomar: true,
    pode_reiniciar: true,
    retomada_de: 600,
  }));

  await expect(page.getByTestId('btn-download-retomar')).toBeVisible();
  await expect(page.getByTestId('btn-download-cancelar')).toBeHidden();

  await page.getByTestId('btn-download-retomar').click();
  await expect(page.getByTestId('btn-download-retomar')).toBeHidden();

  const pedidos = await page.evaluate(
    () => (window as unknown as { __dl: { pedido?: unknown } }).__dl.pedido,
  );
  const chamadas = await page.evaluate(
    () => (window as unknown as { __dl: { chamadas?: number } }).__dl.chamadas,
  );
  expect(chamadas).toBe(2);
  expect(pedidos).toEqual(pedido);
});

// ── #2085 S02 — diretórios por origem na tela ────────────────────────────────
// A vista vem pronta do core (`setup_diretorios_vista`): a tela só desenha os
// três papéis, nunca decide quem pode escolher. Caminho fixo do gerenciador não
// vira campo; origem desconhecida não promete nada; salvar relê as escolhas e
// manda o documento inteiro de volta ao core, que valida de novo.

function papeisDirs(
  fixacoes: Array<'livre' | 'indefinida' | { gerenciador: string }>,
  caminhos: Array<string | null> = [null, null, null],
) {
  const nomes = ['programa', 'dados', 'modelos'];
  return nomes.map((papel, i) => ({
    papel,
    caminho: caminhos[i],
    fixacao: fixacoes[i],
    escolhivel: fixacoes[i] === 'livre',
    mensagem: fixacoes[i] === 'livre'
      ? 'diretorio escolhido por voce'
      : fixacoes[i] === 'indefinida'
        ? 'origem desconhecida: nenhum diretorio sera prometido'
        : 'arquivo do gerenciador nativo: o caminho e do pacote, nao uma escolha',
  }));
}

function vistaDirs(
  codigo: string,
  fixacoes: Array<'livre' | 'indefinida' | { gerenciador: string }>,
  opts: { motivo?: string | null; caminhos?: Array<string | null>; mensagem?: string } = {},
) {
  return {
    codigo,
    motivo: opts.motivo ?? null,
    mensagem: opts.mensagem || codigo,
    papeis: papeisDirs(fixacoes, opts.caminhos),
  };
}

function escolhasComDestino(destino: { programa: string; dados: string; modelos: string }) {
  return {
    versao: 1,
    intencao: 'instalar',
    idioma: 'pt-BR',
    destino,
    backend: { canal: 'local', modelo: '' },
    identidade: { nome: '', prompt: '' },
    canal: { tipo: 'app' },
    credencial_provedor: false,
    credencial_canal: false,
  };
}

async function comDiretorios(
  page: Page,
  vistas: unknown[],
  opts: { escolhas?: unknown; gravar?: unknown[] } = {},
) {
  await instalarTauriFalso(page);
  await page.addInitScript(
    ([vs, escolhas, gravar]) => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: {
          setup_diretorios_vista: vs,
          // Bootstrap (idioma) e o salvar leem as escolhas: mesma resposta nas duas.
          setup_escolhas_ler: escolhas ? [escolhas, escolhas] : [],
          setup_escolhas_gravar: gravar || [null],
        },
      };
    },
    [vistas, opts.escolhas ?? null, opts.gravar ?? null] as [unknown[], unknown, unknown],
  );
  await page.goto(PAGE_URL);
}

test.describe('#2085 — diretórios do programa, dados e modelos na tela', () => {
  test('instalação nativa trava programa e dados e deixa os modelos escolhíveis', async ({ page }) => {
    await comDiretorios(page, [
      vistaDirs('ok', [{ gerenciador: 'apt' }, { gerenciador: 'apt' }, 'livre'], {
        caminhos: ['/usr/bin', '/usr/share/garraia', '/home/u/.garra/models'],
      }),
    ]);

    await expect(page.getByTestId('dirs-papeis')).toBeHidden();
    await page.getByTestId('btn-dirs-ver').click();

    await expect(page.getByTestId('dirs-papeis')).toBeVisible();
    await expect(page.getByTestId('dirs-campo-programa')).toBeHidden();
    await expect(page.getByTestId('dirs-campo-dados')).toBeHidden();
    await expect(page.getByTestId('dirs-campo-modelos')).toBeVisible();
    await expect(page.getByTestId('dirs-campo-modelos')).toHaveValue('/home/u/.garra/models');
    await expect(page.getByTestId('dirs-programa')).toContainText('Diretório do programa');
    await expect(page.getByTestId('dirs-programa')).toContainText('gerenciador');
    await expect(page.getByTestId('btn-dirs-salvar')).toBeEnabled();

    const invokes = await page.evaluate(
      () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
    );
    expect(invokes.filter((i) => i.cmd === 'setup_diretorios_vista')).toHaveLength(1);
  });

  test('instalação direta mostra os três campos e salvar devolve o documento relido', async ({ page }) => {
    const escolhas = escolhasComDestino({
      programa: '/home/u/.local/bin',
      dados: '/home/u/.garra',
      modelos: '/home/u/.garra/models',
    });
    await comDiretorios(
      page,
      [
        vistaDirs('definir_diretorios', ['livre', 'livre', 'livre']),
        vistaDirs('ok', ['livre', 'livre', 'livre'], {
          caminhos: ['/opt/garra', '/srv/garra', '/srv/modelos'],
        }),
      ],
      { escolhas },
    );

    await page.getByTestId('btn-dirs-ver').click();
    await expect(page.getByTestId('dirs-campo-programa')).toBeVisible();
    await expect(page.getByTestId('dirs-campo-dados')).toBeVisible();
    await expect(page.getByTestId('dirs-campo-modelos')).toBeVisible();

    await page.getByTestId('dirs-campo-programa').fill('/opt/garra');
    await page.getByTestId('dirs-campo-dados').fill('/srv/garra');
    await page.getByTestId('dirs-campo-modelos').fill('/srv/modelos');
    await page.getByTestId('btn-dirs-salvar').click();

    await expect(page.getByTestId('dirs-status')).toContainText('conferidos');
    await expect(page.getByTestId('dirs-erro')).toBeHidden();

    const gravado = await page.evaluate(() => {
      const inv = (window as unknown as { __invokes: Array<{ cmd: string; args: unknown }> }).__invokes;
      return inv.filter((i) => i.cmd === 'setup_escolhas_gravar').map((i) => i.args);
    });
    expect(gravado).toHaveLength(1);
    const args = gravado[0] as { escolhas: { destino: Record<string, string>; idioma: string } };
    expect(args.escolhas.destino).toEqual({
      programa: '/opt/garra',
      dados: '/srv/garra',
      modelos: '/srv/modelos',
    });
    // O resto do documento vem do core, não da tela.
    expect(args.escolhas.idioma).toBe('pt-BR');
  });

  test('origem desconhecida não promete campo nem salvar', async ({ page }) => {
    await comDiretorios(page, [
      vistaDirs('informar_origem', ['indefinida', 'indefinida', 'indefinida']),
    ]);

    await page.getByTestId('btn-dirs-ver').click();

    await expect(page.getByTestId('dirs-papeis')).toBeVisible();
    await expect(page.getByTestId('dirs-campo-programa')).toBeHidden();
    await expect(page.getByTestId('dirs-campo-dados')).toBeHidden();
    await expect(page.getByTestId('dirs-campo-modelos')).toBeHidden();
    await expect(page.getByTestId('btn-dirs-salvar')).toBeDisabled();
    await expect(page.getByTestId('dirs-status')).toContainText('de onde vem a instalação');
  });

  test('caminhos inválidos mostram o motivo do core e nunca viram sucesso', async ({ page }) => {
    await comDiretorios(
      page,
      [vistaDirs('corrigir_diretorios', ['livre', 'livre', 'livre'], { motivo: 'iguais' })],
      {
        escolhas: escolhasComDestino({
          programa: '/opt/garra',
          dados: '/opt/garra',
          modelos: '/opt/garra/models',
        }),
      },
    );

    await page.getByTestId('btn-dirs-ver').click();

    await expect(page.getByTestId('dirs-erro')).toBeVisible();
    await expect(page.getByTestId('dirs-erro')).toContainText('iguais');
    await expect(page.getByTestId('dirs-status')).not.toContainText('conferidos');
  });

  test('falha do comando vira erro acionável e a nova tentativa renderiza', async ({ page }) => {
    await comDiretorios(page, [
      { __rejeitar: 'sonda indisponível' },
      vistaDirs('ok', ['livre', 'livre', 'livre']),
    ]);

    await page.getByTestId('btn-dirs-ver').click();
    await expect(page.getByTestId('dirs-erro')).toBeVisible();
    await expect(page.getByTestId('dirs-erro')).toContainText('sonda indisponível');
    await expect(page.getByTestId('btn-dirs-ver')).toBeEnabled();

    await page.getByTestId('btn-dirs-ver').click();
    await expect(page.getByTestId('dirs-papeis')).toBeVisible();
    await expect(page.getByTestId('dirs-erro')).toBeHidden();
  });

  test('trocar de idioma repinta os diretórios já exibidos', async ({ page }) => {
    await comDiretorios(page, [
      vistaDirs('ok', ['livre', 'livre', 'livre'], {
        caminhos: ['/opt/garra', '/srv/garra', '/srv/modelos'],
      }),
    ]);

    await page.getByTestId('btn-dirs-ver').click();
    await expect(page.getByTestId('dirs-programa')).toContainText('Diretório do programa');

    await page.getByTestId('setup-idioma').selectOption('en');
    await expect(page.getByTestId('dirs-programa')).toContainText('program directory');
    await expect(page.getByTestId('btn-dirs-salvar')).toContainText('Save directories');
  });
});

test.describe('#2087 S04-ab — restaurar a credencial a partir da cópia confirmada', () => {
  const VISTA_RESTAURAVEL = {
    estado: 'nao_configurado',
    codigo: 'credencial_restauravel',
    mensagem: 'A credencial sumiu, mas há uma cópia confirmada no chaveiro.',
    acao: 'restaurar_backup',
    acao_codigo: 'restaurar_backup',
    coletar_valor: true,
    alternativa: false,
  };

  function comRestauracao(page: Page, porComando: Record<string, unknown[]>) {
    return page.addInitScript((cfg) => {
      (window as unknown as { __cfg: unknown }).__cfg = { porComando: cfg, delayMs: 0 };
    }, porComando);
  }

  test('a cópia confirmada vira botão e a restauração repinta a vista', async ({ page }) => {
    await instalarTauriFalso(page);
    await comRestauracao(page, {
      setup_credenciais_estado: [VISTA_RESTAURAVEL],
      setup_credenciais_restaurar: [
        {
          estado: 'configurado',
          codigo: 'credencial_configurada',
          mensagem: 'Credencial guardada no chaveiro do sistema e pronta para uso.',
          acao: 'nenhuma',
          acao_codigo: 'nenhuma',
          coletar_valor: false,
          alternativa: false,
        },
      ],
    });
    await page.goto(PAGE_URL);

    await expect(page.getByTestId('credenciais-valor')).toHaveText('Cópia confirmada');
    await expect(page.getByTestId('btn-credenciais-restaurar')).toBeVisible();
    await expect(page.getByTestId('btn-credenciais-restaurar')).toHaveText('Restaurar do backup');

    await page.getByTestId('btn-credenciais-restaurar').click();

    await expect(page.getByTestId('credenciais-valor')).toHaveText('Credencial guardada');
    await expect(page.getByTestId('btn-credenciais-restaurar')).toBeHidden();
    await expect(page.getByTestId('credenciais-erro')).toBeHidden();

    const chamadas = await page.evaluate(
      () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
    );
    expect(chamadas.filter((c) => c.cmd === 'setup_credenciais_restaurar')).toHaveLength(1);
  });

  test('restauração recusada mostra o motivo e mantém o botão para nova tentativa', async ({
    page,
  }) => {
    await instalarTauriFalso(page);
    await comRestauracao(page, {
      setup_credenciais_estado: [VISTA_RESTAURAVEL],
      setup_credenciais_restaurar: [{ __rejeitarCom: 'backup_ilegivel' }],
    });
    await page.goto(PAGE_URL);

    await page.getByTestId('btn-credenciais-restaurar').click();

    await expect(page.getByTestId('credenciais-erro')).toBeVisible();
    await expect(page.getByTestId('credenciais-erro')).toContainText('backup_ilegivel');
    await expect(page.getByTestId('btn-credenciais-restaurar')).toBeVisible();
    await expect(page.getByTestId('btn-credenciais-restaurar')).toBeEnabled();
  });

  test('sem cópia confirmada não há botão de restauração', async ({ page }) => {
    await instalarTauriFalso(page);
    await comRestauracao(page, {
      setup_credenciais_estado: [
        {
          estado: 'nao_configurado',
          codigo: 'credencial_nao_configurada',
          mensagem: 'Ainda não há credencial guardada.',
          acao: 'configurar',
          acao_codigo: 'configurar',
          coletar_valor: true,
          alternativa: false,
        },
      ],
    });
    await page.goto(PAGE_URL);

    await expect(page.getByTestId('credenciais-valor')).toHaveText('Sem credencial');
    await expect(page.getByTestId('btn-credenciais-restaurar')).toBeHidden();
  });
});

test.describe('#2087 S04-y — desbloqueio gráfico do chaveiro do SO na tela', () => {
  async function comAlvo(
    page: Page,
    estadoInicial: unknown,
    respostaDesbloqueio: unknown,
  ) {
    await instalarTauriFalso(page);
    await page.addInitScript(
      ([inicial, desbloqueio]) => {
        (window as unknown as { __cfg: unknown }).__cfg = {
          porComando: {
            setup_credenciais_estado: [inicial],
            setup_credenciais_desbloquear_so: [desbloqueio],
          },
        };
      },
      [estadoInicial, respostaDesbloqueio] as [unknown, unknown],
    );
    await page.goto(PAGE_URL);
  }

  const bloqueadoSo = {
    estado: 'bloqueado',
    codigo: 'cofre_bloqueado',
    mensagem: 'O chaveiro do sistema está trancado. Desbloqueie para o Garra guardar e usar a credencial.',
    acao: 'desbloquear_grafico',
    acao_codigo: 'desbloquear_grafico',
    coletar_valor: false,
    alternativa: false,
  };

  test('chaveiro trancado oferece o diálogo do SO e relê o estado depois', async ({ page }) => {
    await comAlvo(page, bloqueadoSo, {
      resultado: 'desbloqueado',
      vista: {
        estado: 'configurado',
        codigo: 'credencial_configurada',
        mensagem: 'Credencial guardada no chaveiro do sistema e pronta para uso.',
        acao: 'nenhuma',
        acao_codigo: 'nenhuma',
        coletar_valor: false,
        alternativa: false,
      },
    });

    const botao = page.getByTestId('btn-credenciais-desbloquear-so');
    await expect(botao).toBeVisible();
    await expect(page.getByTestId('credenciais-alternativa')).toBeHidden();

    await botao.click();

    await expect(page.getByTestId('credenciais-valor')).toHaveText('Credencial guardada');
    await expect(botao).toBeHidden();
    await expect(page.getByTestId('credenciais-so-status')).toBeHidden();
    const invocacoes = await page.evaluate(
      () => (window as unknown as { __invokes: Array<{ cmd: string }> }).__invokes,
    );
    expect(invocacoes.some((i) => i.cmd === 'setup_credenciais_desbloquear_so')).toBe(true);
  });

  test('diálogo que não destranca não promete credencial guardada', async ({ page }) => {
    await comAlvo(page, bloqueadoSo, {
      resultado: 'nao_concluido',
      vista: bloqueadoSo,
    });

    const botao = page.getByTestId('btn-credenciais-desbloquear-so');
    await botao.click();

    await expect(page.getByTestId('credenciais-valor')).toHaveText('Chaveiro trancado');
    await expect(page.getByTestId('credenciais-so-status')).toBeVisible();
    await expect(page.getByTestId('credenciais-so-status')).toContainText('não concluiu o desbloqueio');
    await expect(botao).toBeVisible();
  });

  test('alternativa própria não mostra o botão do diálogo do SO', async ({ page }) => {
    await comAlvo(
      page,
      {
        estado: 'bloqueado',
        codigo: 'cofre_bloqueado',
        mensagem: 'O cofre próprio está bloqueado.',
        acao: 'desbloquear_grafico',
        acao_codigo: 'desbloquear_grafico',
        coletar_valor: false,
        alternativa: true,
      },
      { resultado: 'nao_solicitado', vista: bloqueadoSo },
    );

    await expect(page.getByTestId('credenciais-alternativa')).toBeVisible();
    await expect(page.getByTestId('btn-credenciais-desbloquear-so')).toBeHidden();
  });

  test('cofre do serviço do sistema encaminha a sessão do usuário na tela', async ({ page }) => {
    // Vista que o core entrega quando o processo é serviço do sistema e o
    // chaveiro está trancado (#2087, S04-ai). A tela não pode dizer "Estado
    // desconhecido" nem oferecer um diálogo gráfico que não existe ali.
    await comAlvo(
      page,
      {
        estado: 'bloqueado',
        codigo: 'cofre_da_sessao_do_usuario',
        mensagem:
          'O chaveiro desta credencial pertence à sessão do usuário. O Garra está rodando como serviço do sistema e não abre o diálogo do chaveiro: abra o Garra na sessão do usuário para desbloqueá-lo.',
        acao: 'abrir_sessao_do_usuario',
        acao_codigo: 'abrir_sessao_do_usuario',
        coletar_valor: false,
        alternativa: false,
      },
      { resultado: 'nao_solicitado', vista: bloqueadoSo },
    );

    await expect(page.getByTestId('credenciais-valor')).toHaveText('Sessão do usuário');
    await expect(page.getByTestId('credenciais-valor')).not.toHaveText('Estado desconhecido');
    await expect(page.getByTestId('credenciais-mensagem')).toContainText('sessão do usuário');
    await expect(page.getByTestId('btn-credenciais-desbloquear-so')).toBeHidden();
    await expect(page.getByTestId('credenciais-alternativa')).toBeHidden();
    await expect(page.getByTestId('btn-credenciais-restaurar')).toBeHidden();
  });
});

// ---- Retomada da instalação interrompida (#2084, S01) ----------------------
// O core persiste `setup-checkpoint.json` (o comando `setup_checkpoint_ler`
// existe e está registrado na casca). Sem a tela ler esse checkpoint ao abrir,
// fechar o Setup no meio da jornada perde o que já foi validado e a pessoa
// recomeça do zero — a retomada que o S01 exige nunca chega ao usuário.
test.describe('retomada de instalação interrompida (#2084, S01)', () => {
  const checkpoint = {
    versao: 1,
    intencao: 'instalar',
    etapas: {
      idioma: 'validado',
      destino: 'validado',
      preparacao: 'aguardando_acao',
      inteligencia: 'nao_iniciado',
    },
    concluido: false,
    versao_programa: null,
  };

  async function comCheckpoint(page: Page, resposta: unknown) {
    await instalarTauriFalso(page);
    await page.addInitScript((cp) => {
      (window as unknown as { __cfg: unknown }).__cfg = {
        porComando: { setup_checkpoint_ler: [cp] },
      };
    }, resposta);
    await page.goto(PAGE_URL);
  }

  test('reabrir mostra as etapas registradas e de onde retomar', async ({ page }) => {
    await comCheckpoint(page, checkpoint);

    await expect(page.getByTestId('retomada')).toBeVisible();
    await expect(page.getByTestId('retomada-etapa-idioma')).toContainText('Idioma');
    await expect(page.getByTestId('retomada-etapa-idioma')).toContainText('validada');
    await expect(page.getByTestId('retomada-etapa-destino')).toContainText('validada');
    await expect(page.getByTestId('retomada-etapa-preparacao')).toContainText(
      'aguardando ação',
    );
    // Etapa `nao_iniciado` não é progresso: não entra na lista.
    await expect(page.getByTestId('retomada-etapa-inteligencia')).toHaveCount(0);
    await expect(page.getByTestId('retomada-proximo')).toContainText('Preparação');
  });

  test('sem checkpoint legível a tela não mostra retomada e segue utilizável', async ({ page }) => {
    await comCheckpoint(page, { __rejeitar: 'checkpoint ilegivel' });

    await expect(page.getByTestId('retomada')).toBeHidden();
    await expect(page.getByTestId('btn-verificar')).toBeEnabled();
  });

  test('instalação concluída não oferece retomar', async ({ page }) => {
    await comCheckpoint(page, {
      ...checkpoint,
      etapas: { idioma: 'validado', destino: 'validado', teste_conversa: 'validado' },
      concluido: true,
    });

    await expect(page.getByTestId('retomada')).toBeHidden();
  });
});
