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
import { test, expect, type Page } from '@playwright/test';

const PAGE_URL = new URL('../ui/setup.html', import.meta.url).href;

/** Fake `window.__TAURI__`, instalado ANTES de a pagina carregar. */
async function instalarTauriFalso(page: Page) {
  await page.addInitScript(() => {
    const invokes: Array<{ cmd: string; args: unknown }> = [];
    (window as unknown as { __invokes: typeof invokes }).__invokes = invokes;
    const cfg = () =>
      ((window as unknown as { __cfg?: Record<string, unknown> }).__cfg || {});
    (window as unknown as { __TAURI__: unknown }).__TAURI__ = {
      core: {
        invoke(cmd: string, args: unknown) {
          invokes.push({ cmd, args });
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
