# Cambios

## 0.1.1 — 2026-12-14

- Linux: fix the grey (blank) window with the proprietary NVIDIA driver by turning off WebKitGTK's DMA-BUF renderer when that driver is loaded.

## 0.1.0 — 14 de diciembre de 2026

Primera versión.

- Servidores agrupados con buscador, colores y etiquetas.
- Autenticación con archivo .pem (RSA, ed25519, ECDSA, con o sin frase de paso), contraseña o agente SSH.
- Host de salto (`ssh -J`).
- Sesiones en pestañas: reordenar arrastrando, cerrar con la rueda, vista dividida.
- Almacén cifrado de claves con la llave maestra en el llavero del sistema.
- Verificación de la huella del servidor (known_hosts propio).
- Tipografía configurable con lista de fuentes del sistema; Inter y JetBrains Mono por defecto.
