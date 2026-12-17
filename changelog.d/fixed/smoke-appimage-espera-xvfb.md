- **O smoke do AppImage do desktop espera o Xvfb abrir o display antes de subir o app.** O script
  dava um `sleep 1` fixo e, num runner lento, o app subia antes do display aceitar conexao e o GTK
  morria com "Failed to initialize GTK" — falha do teste, nao do app. Agora o
  `smoke-appimages-linux.sh` espera o socket `/tmp/.X11-unix/X77` (ate 15 s) e reprova com o log do
  Xvfb se ele nao abrir.
