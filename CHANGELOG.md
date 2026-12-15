# Changelog

## 0.1.2 — December 14, 2026

- The app, its messages and the documentation are now in English.

## 0.1.1 — December 14, 2026

- Linux: fix the grey (blank) window with the proprietary NVIDIA driver by turning off WebKitGTK's DMA-BUF renderer when that driver is loaded.

## 0.1.0 — December 14, 2026

First release.

- Grouped servers with search, colors and tags.
- Authentication with a .pem file (RSA, ed25519, ECDSA, with or without a passphrase), password or SSH agent.
- Jump host (`ssh -J`).
- Tabbed sessions: drag to reorder, middle-click to close, split view.
- Encrypted key vault with the master key in the system keyring.
- Server fingerprint verification (Bastión's own known_hosts).
- Configurable typography with a list of system fonts; Inter and JetBrains Mono by default.
