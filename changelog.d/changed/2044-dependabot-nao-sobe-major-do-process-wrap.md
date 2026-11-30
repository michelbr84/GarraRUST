- **Dependabot deixa de propor major do `process-wrap` sozinho (#2044).** A
  dependencia direta do `garraia-agents` so nomeia os traits do `process-wrap`
  que o `rmcp` usa por baixo; com o major 11 de um lado e o `^10.0` do `rmcp`
  do outro, o build cai com `E0277` em `mcp/manager.rs`. O major passa a subir
  a mao, junto com o `rmcp` que o pedir; patch e minor seguem pelo grupo.
