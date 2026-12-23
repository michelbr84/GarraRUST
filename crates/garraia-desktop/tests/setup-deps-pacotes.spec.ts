/**
 * Garra Setup (#2094, S11) — bloco "Dependências do pacote" sem Tauri.
 *
 * Abre `ui/setup.html` por file:// com um `window.__TAURI__` falso e prova as
 * três regras que a vista do core existe para garantir:
 *   1. `bloqueado` mostra a lista e o comando do core — e o comando é só texto:
 *      a tela não executa nada (nenhum invoke além de plano e preparo);
 *   2. `nao_medido` NÃO vira lista nem comando, mesmo que a casca mande os
 *      campos preenchidos — ausência de medida não é ausência de pacote;
 *   3. sem formato medido (DMG/MSI/binário) a tela diz "não se aplica" e nem
 *      chama `setup_pacotes_preparo`, em vez de assumir `deb`.
 * Também cobre: completude com opcionais, erro acionável com nova tentativa e
 * repintura ao trocar de idioma.
 */
import { test, expect, type Page } from '@playwright/test';

const PAGE_URL = new URL('../ui/setup.html', import.meta.url).href;

type Config = {
  plano?: unknown[] | Error;
  preparo?: unknown[] | Error;
  delayMs?: number;
};

/** Fake `window.__TAURI__` com filas por comando, instalado antes do load. */
async function instalarTauriFalso(page: Page, cfg: Config = {}) {
  await page.addInitScript((config) => {
    const invokes: Array<{ cmd: string; args: unknown }> = [];
    (window as unknown as { __invokes: typeof invokes }).__invokes = invokes;
    const filas: Record<string, unknown[]> = {
      setup_plano_vista: [...(Array.isArray(config.plano) ? config.plano : [])],
      setup_pacotes_preparo: [...(Array.isArray(config.preparo) ? config.preparo : [])],
    };

    (window as unknown as { __TAURI__: unknown }).__TAURI__ = {
      event: { listen: () => Promise.resolve(() => {}) },
      core: {
        invoke(cmd: string, args: unknown) {
          invokes.push({ cmd, args });
          const fila = filas[cmd];
          if (!fila) return Promise.resolve();
          return new Promise((resolve, reject) => {
            setTimeout(() => {
              // `{ __rejeitar: 'msg' }` rejeita, como o Tauri faz com
              // `Result<_, E>` — o marcador sobrevive à serialização do
              // addInitScript, um `Error` real não.
              const item = fila.length > 0 ? fila.shift() : undefined;
              const marcado = item as { __rejeitar?: string } | undefined;
              if (marcado && marcado.__rejeitar !== undefined) {
                reject(new Error(marcado.__rejeitar));
              } else {
                resolve(item);
              }
            }, Number(config.delayMs || 0));
          });
        },
      },
    };
  }, cfg);
}

function plano(formato: string | undefined) {
  return {
    vista: {
      passos: [
        { etapa: 'baixar', download_bytes: 50 * 1024 * 1024, disco_bytes: 50 * 1024 * 1024 },
      ],
      download_total: 50 * 1024 * 1024,
      disco_total: 50 * 1024 * 1024,
      espaco_necessario: 100 * 1024 * 1024,
      espaco_disponivel: 10 * 1024 * 1024 * 1024,
      cabe: true,
      falta_bytes: 0,
      requer_elevacao: formato === 'deb' || formato === 'rpm',
      tem_passo_destrutivo: false,
    },
    instalado_estimado: false,
    ...(formato ? { formato_pacote: formato } : {}),
  };
}

function vista(over: Record<string, unknown> = {}) {
  return {
    alvo: 'deb',
    estado: 'bloqueado',
    faltando: ['libwebkit2gtk-4.1-0', 'libgtk-3-0'],
    opcionais_faltando: [],
    comando: 'sudo apt-get install -y libwebkit2gtk-4.1-0 libgtk-3-0',
    alternativa: null,
    motivo: null,
    ...over,
  };
}

function invocacoes(page: Page) {
  return page.evaluate(
    () => (window as unknown as { __invokes: Array<{ cmd: string; args: unknown }> }).__invokes,
  );
}

test('bloqueado mostra os pacotes e o comando do core, sem executar nada', async ({ page }) => {
  await instalarTauriFalso(page, {
    plano: [plano('deb')],
    preparo: [vista()],
  });
  await page.goto(PAGE_URL);
  await expect(page.getByTestId('deps')).toBeHidden();
  // A propria tela chama outros comandos no boot; o que se mede aqui e o
  // delta do clique.
  const antes = (await invocacoes(page)).length;

  await page.getByTestId('btn-deps').click();

  await expect(page.getByTestId('deps')).toBeVisible();
  await expect(page.getByTestId('deps-estado')).toHaveText('Faltam pacotes do sistema');
  await expect(page.getByTestId('card-deps-faltando')).toBeVisible();
  // A cor de alerta vem de `.estado-insuficiente .valor`: a classe e do card.
  await expect(page.getByTestId('card-deps-estado')).toHaveClass(/estado-insuficiente/);
  await expect(page.getByTestId('deps-faltando').locator('li')).toHaveCount(2);
  await expect(page.getByTestId('deps-faltando')).toContainText('libwebkit2gtk-4.1-0');
  await expect(page.getByTestId('card-deps-comando')).toBeVisible();
  await expect(page.getByTestId('deps-comando')).toHaveText(
    'sudo apt-get install -y libwebkit2gtk-4.1-0 libgtk-3-0',
  );
  await expect(page.getByTestId('deps-resumo')).toContainText('Faltam 2 pacote(s)');
  await expect(page.getByTestId('deps-status')).toBeHidden();
  await expect(page.getByTestId('btn-deps')).toBeEnabled();

  const chamadas = await invocacoes(page);
  // O formato medido veio do plano; o preparo recebeu exatamente `deb`.
  const preparo = chamadas.filter((c) => c.cmd === 'setup_pacotes_preparo');
  expect(preparo).toHaveLength(1);
  expect(preparo[0].args).toEqual({ alvo: 'deb' });
  // A tela não chama nada que execute o comando: o clique só resolve o plano
  // e mede os pacotes.
  expect(chamadas.slice(antes).map((c) => c.cmd)).toEqual([
    'setup_plano_vista',
    'setup_pacotes_preparo',
  ]);
});

test('nao_medido nunca vira lista nem comando, mesmo com payload preenchido', async ({
  page,
}) => {
  await instalarTauriFalso(page, {
    plano: [plano('rpm')],
    preparo: [
      vista({
        alvo: 'rpm',
        estado: 'nao_medido',
        // Casca errada de propósito: os campos vêm preenchidos.
        faltando: ['pacote-inventado'],
        comando: 'sudo dnf install pacote-inventado',
        motivo: 'gerenciador_nao_identificado',
      }),
    ],
  });
  await page.goto(PAGE_URL);
  await page.getByTestId('btn-deps').click();

  await expect(page.getByTestId('deps-estado')).toHaveText('Não foi possível medir este sistema');
  await expect(page.getByTestId('deps-motivo')).toBeVisible();
  await expect(page.getByTestId('deps-motivo')).toContainText('não foi identificado');
  await expect(page.getByTestId('card-deps-faltando')).toBeHidden();
  await expect(page.getByTestId('card-deps-comando')).toBeHidden();
  await expect(page.getByTestId('deps-resumo')).toContainText('não quer dizer que falte algum');

  const corpo = await page.locator('body').innerText();
  expect(corpo).not.toContain('pacote-inventado');
  expect(corpo).not.toContain('dnf install');
});

test('formato sem preparo diz nao se aplica e nao chama o preparo', async ({ page }) => {
  await instalarTauriFalso(page, { plano: [plano(undefined)] });
  await page.goto(PAGE_URL);
  await page.getByTestId('btn-deps').click();

  await expect(page.getByTestId('deps-estado')).toHaveText(
    'Este pacote não usa o preparo de dependências',
  );
  await expect(page.getByTestId('deps-resumo')).toContainText('não é .deb, .rpm nem AppImage');
  const chamadas = await invocacoes(page);
  expect(chamadas.filter((c) => c.cmd === 'setup_pacotes_preparo')).toHaveLength(0);
});

test('completo com opcionais nao mostra comando e lista o que degrada', async ({ page }) => {
  await instalarTauriFalso(page, {
    plano: [plano('appimage')],
    preparo: [
      vista({
        alvo: 'appimage',
        estado: 'completo',
        faltando: [],
        opcionais_faltando: ['libayatana-appindicator3-1'],
        comando: null,
      }),
    ],
  });
  await page.goto(PAGE_URL);
  await page.getByTestId('btn-deps').click();

  await expect(page.getByTestId('deps-estado')).toHaveText('Tudo pronto para este formato');
  await expect(page.getByTestId('card-deps-opcionais')).toBeVisible();
  await expect(page.getByTestId('deps-opcionais')).toContainText('libayatana-appindicator3-1');
  await expect(page.getByTestId('card-deps-comando')).toBeHidden();
  await expect(page.getByTestId('deps-resumo')).toContainText('Opcionais ausentes');
  const preparo = (await invocacoes(page)).filter((c) => c.cmd === 'setup_pacotes_preparo');
  expect(preparo[0].args).toEqual({ alvo: 'appimage' });
});

test('comando que falha mostra erro acionavel e a nova tentativa funciona', async ({ page }) => {
  await instalarTauriFalso(page, {
    plano: [plano('deb')],
    preparo: [{ __rejeitar: 'ler os pacotes do sistema: sem permissao' }, vista()],
  });
  await page.goto(PAGE_URL);

  await page.getByTestId('btn-deps').click();
  await expect(page.getByTestId('deps-erro')).toBeVisible();
  await expect(page.getByTestId('deps-erro')).toContainText('sem permissao');
  await expect(page.getByTestId('deps-erro')).toContainText('Nada foi instalado');
  await expect(page.getByTestId('btn-deps')).toBeEnabled();

  await page.getByTestId('btn-deps').click();
  await expect(page.getByTestId('deps')).toBeVisible();
  await expect(page.getByTestId('deps-erro')).toBeHidden();
  expect((await invocacoes(page)).filter((c) => c.cmd === 'setup_pacotes_preparo')).toHaveLength(
    2,
  );
});

test('trocar de idioma repinta o preparo ja exibido', async ({ page }) => {
  await instalarTauriFalso(page, {
    plano: [plano('deb')],
    preparo: [vista()],
  });
  await page.goto(PAGE_URL);
  await page.getByTestId('btn-deps').click();
  await expect(page.getByTestId('deps-estado')).toHaveText('Faltam pacotes do sistema');

  await page.locator('#setup-idioma').selectOption('en');
  await expect(page.getByTestId('deps-estado')).toHaveText('System packages are missing');
  await expect(page.getByTestId('deps-faltando')).toContainText('libwebkit2gtk-4.1-0');
});

test('trocar de idioma repinta tambem o nao se aplica', async ({ page }) => {
  await instalarTauriFalso(page, { plano: [plano(undefined)] });
  await page.goto(PAGE_URL);
  await page.getByTestId('btn-deps').click();
  await expect(page.getByTestId('deps-estado')).toHaveText(
    'Este pacote não usa o preparo de dependências',
  );
  const antes = await page.getByTestId('deps-resumo').innerText();

  await page.locator('#setup-idioma').selectOption('en');
  await expect(page.getByTestId('deps-estado')).not.toHaveText(
    'Este pacote não usa o preparo de dependências',
  );
  await expect(page.getByTestId('deps-resumo')).not.toHaveText(antes);
});
