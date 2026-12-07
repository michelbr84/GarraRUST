- **Trava de instalação por diretório (#2085).** `garraia-desktop-core::instalacao::trava`
  impede que dois assistentes de instalação escrevam no mesmo diretório ao mesmo tempo:
  arquivo `instalacao.lock` criado de forma atômica e exclusiva, com dono (`pid` e
  instante) e sem dado sensível. Reentrar pelo mesmo processo é idempotente (voltar uma
  etapa não é concorrência); liberar recusa apagar a trava de outro dono; trava órfã só é
  recuperada quando a casca comprova que o processo morreu, porque recuperar por idade
  corromperia uma instalação em andamento. Arquivo ilegível falha fechado — não autoriza
  assumir nem apagar.
