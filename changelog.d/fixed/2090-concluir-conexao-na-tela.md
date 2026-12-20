A tela do Setup não tinha gesto nenhum no estado "aguardando confirmação da
conta": o login Cloud voltava do navegador com a conta autorizada e o vínculo
ficava parado ali para sempre. Agora o estado oferece a ação `concluir_conexao`,
o botão "Concluir conexão" prova a sessão e grava no cofre — e o comando da
casca (`setup_nuvem_concluir`) deixou de pedir modelo e instância à webview:
a identidade sai da autorização que o serviço devolveu, não de um formulário
que não tem esse dado.
