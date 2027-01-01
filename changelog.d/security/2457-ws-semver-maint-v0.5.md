- **`ws` 8.23.1 -> 8.23.4 na ponte do WhatsApp, linha v0.5 (GHSA-rx28-c24h-x234,
  GHSA-w7p6-25gg-jppr, GHSA-8862-65x6-997w e GHSA-25qv-j4h4-x525).** Quem controlasse o outro
  lado do WebSocket podia travar ou derrubar a ponte do numero vinculado, ou esgotar a memoria
  dela. O `semver` tambem sobe (GHSA-rfgr-cjwv-66j6). Muda so o `package-lock.json` da ponte.
