/**
 * Opens the admin panel signed in, shared by every admin spec.
 *
 * `/admin/api/login` takes 10 requests per minute per client IP, and the whole
 * suite comes from one address. So each worker signs in through the form once
 * and later tests reuse the session cookie, the way a returning browser does:
 * the panel restores the session from `GET /admin/api/me` on load.
 */
import type { Page } from '@playwright/test';

const ADMIN_USER = process.env.GARRAIA_ADMIN_USER ?? 'admin';
const ADMIN_PASS = process.env.GARRAIA_ADMIN_PASS ?? 'admin123';
const SESSION_COOKIE = 'garraia_admin_session';

type Cookies = Awaited<ReturnType<ReturnType<Page['context']>['cookies']>>;

/** The session this worker opened; a new worker starts without one. */
let session: Cookies = [];

export async function login(page: Page): Promise<void> {
  if (session.length > 0) await page.context().addCookies(session);
  await page.goto('/admin');

  const app = page.locator('#view-app');
  const setupBtn = page.locator('#setup-btn');
  const loginBtn = page.locator('#login-btn');
  await app.or(setupBtn).or(loginBtn).filter({ visible: true }).first()
    .waitFor({ state: 'visible', timeout: 10_000 });

  if (await setupBtn.isVisible()) {
    await page.fill('#setup-username', ADMIN_USER);
    await page.fill('#setup-password', ADMIN_PASS);
    await page.fill('#setup-password2', ADMIN_PASS);
    await setupBtn.click();
  } else if (await loginBtn.isVisible()) {
    await page.fill('#login-username', ADMIN_USER);
    await page.fill('#login-password', ADMIN_PASS);
    await loginBtn.click();
  }

  await app.waitFor({ state: 'visible', timeout: 10_000 });
  session = (await page.context().cookies()).filter((c) => c.name === SESSION_COOKIE);
}
