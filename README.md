<p align="center">
  <img src="docs/rafx-logo.png" alt="Rafx-AMD — Dark Roxo Kuromi Edition" width="250">
</p>

<h1 align="center">Rafx-AMD — Dark Roxo Kuromi Edition</h1>

<p align="center">
  <strong>Camada de compatibilidade nativa Xbox Series X|S para Windows (Build Otimizada para AMD Radeon)</strong><br>
  Launcher GUI Unificado (<code>rafx.exe</code>) + Engine Isolada <code>RafxBeta</code> + FidelityFX FSR 4.1 / 3.1.6 / FG + Fixes <code>amdxc64</code> RDNA 3/4 + Multi-Worker Detile
</p>

---

> **Aviso Legal (Apenas Cópias Próprias):** Este repositório contém **exclusivamente código-fonte, shaders de substituição próprios e scripts**. **Nenhum arquivo do jogo, executável proprietário, dump, chave ou DLL de terceiros (AMD FidelityFX, Microsoft D3D12 Agility SDK, NVIDIA Streamline) está incluído.** Você precisa de sua própria cópia legal do título (`game_scarlett_master.exe` + `.rpf`). Projeto independente, sem afiliação ou endosso da Microsoft, AMD, NVIDIA ou dos desenvolvedores/publicadores do título. Consulte [docs/asset-policy.md](docs/asset-policy.md).

---

## O que é o `Rafx-AMD`

**Rafx-AMD** é a ramificação dedicada e otimizada para **GPUs AMD Radeon** (testada em sessões de até 1 hora contínua na **AMD Radeon RX 7600 8 GB**, além de compatibilidade com RDNA 2 / RDNA 3 / RDNA 4). Assim como o irmão **[FaelSemW/Rafx-Nvidia](https://github.com/FaelSemW/Rafx-Nvidia)**, ele entrega o executável único `rafx.exe` com interface **Dark Roxo Cute / Neon Kuromi** (`apps/rafx/rafx.ico` + `docs/rafx-logo.png`), unificando o runtime clássico (**Rafx**) e a engine experimental isolada (**RafxBeta**, base `v1.1.6`).

Sobre a base NVIDIA, **este repositório (`Rafx-AMD`) incorpora otimizações exclusivas de CPU/memória/texturas, correções de crash no driver `amdxc64` e pipeline completo de download/detecção do FidelityFX SDK Desktop (`v2.4.0`)**.

---

## Otimizações Exclusivas e Correções no `Rafx-AMD`

### 1. Estabilidade no Driver AMD (`amdxc64` Fixes)
- **Workaround RDNA4 `amdxc64 32.0.32029.2010` (`beta/crates/rafxbeta-shader/src/emit/bitcode/opt.rs`):** Mantém `dx.op.getDimensions` no ponto original em vez de deduplicar entre blocos, evitando crashes do compilador do driver AMD em **29 compute shaders `CS_RaytracingResolve`**.
- **Isolamento do Prepass de Vidro Quebrável (`beta/crates/rafxbeta-gpu/src/pipeline/make.rs`):** Ignora automaticamente os 6 pipelines problemáticos no `amdxc64` (`c44d456e...`, `7c211406...`, `45085b01...`, `172d48ae...`, `decc0096...`, `a607c07b...`) sem derrubar a sessão (`RAFXBETA_AMD_GLASS_PREPASS=1` permite reativar para testes).
- **Fallback Seguro de Upscaler no Series S (`beta/apps/rafxbeta/src/hooks.rs`):** Quando nenhum upscaler desktop está ativo, redireciona o caminho FidelityFX do console (`7`, `FFX FSR4` de Xbox sem DXIL) para o TAAU nativo do título (`6`), evitando erros de shader/resolução do `amd_fidelityfx_upscaler_xbox.dll`.

### 2. Ganhos de CPU, Texturas e Memória Adicionados Neste Branch
Além dos 5 fast paths base (`RAFXBETA_FAST_HEAP_TABLES`, `RAFXBETA_OPT_COPY_BATCH`, `RAFXBETA_OPT_VIEW_MIRROR`, `RAFXBETA_OPT_LIST_REUSE`, `RAFXBETA_OPT_RELEASE_HELD`), o `Rafx-AMD` adiciona:

- **`RAFXBETA_OPT_TEX_WORKERS` (`beta/crates/rafxbeta-gpu/src/texevents.rs`):** Pool paralelo com **2 a 6 workers** (configurável via `RAFXBETA_TEX_WORKERS`) para *detile* assíncrono de texturas com menor contenção de lock (contra apenas 1 thread única no branch anterior).
- **`RAFXBETA_OPT_UNWATCHED_DIRTY` (`beta/crates/rafxbeta-gpu/src/shadow.rs`):** *Dirty-range diffing* nas cópias de memória sem write-watch na placa, reduzindo trabalho redundante CPU/PCIe.
- **`RAFXBETA_OPT_RELAX_SWEEP_SETTLE` (`beta/crates/rafxbeta-gpu/src/host.rs`):** Intervalo dinâmico do *periodic sweep* escalado conforme a RAM física disponível (relaxa até 60s em máquinas com folga de RAM, suavizando travamentos periódicos).
- **Podagem Periódica em `draw.rs` (`beta/crates/rafxbeta-gpu/src/draw.rs`):** Limpa entradas antigas do mapa `whole` a cada 512 frames (`frame < last + 1024`), segurando consumo de memória em sessões longas.

### 3. FidelityFX SDK Desktop (`v2.4.0`) + Presets de Escala
- **Correção do `RAFXBETA_UPSCALER_SCALE` (`beta/crates/rafxbeta-hle/src/settings.rs`):** Aceita tanto nomes de preset (`"native"`, `"ultra quality"`, `"quality"`, `"balanced"`, `"performance"`, `"ultra performance"`) quanto floats (`0.33..=1.0`), corrigindo a falha em que `"performance"` era ignorado no início do jogo.
- **Download Completo no `scripts/get-amd-fsr.ps1` e `apps/rafx/src/launcher/beta.rs`:** Baixa e valida `amd_fidelityfx_loader_dx12.dll`, `amd_fidelityfx_framegeneration_dx12.dll` **e** `amd_fidelityfx_upscaler_dx12.dll`, permitindo detecção completa de **FidelityFX Upscaler `4.1.2`, `3.1.6`, `2.3.4`**, **FSR Frame Gen `3.1.6` (`2x`)** e **MVFG (`4x`)**.

---

## Nossos Testes & Picos de FPS (AMD Radeon RX 7600 8 GB)

Todos os números abaixo foram registrados diretamente nos logs de teste em hardware AMD (**AMD Radeon RX 7600 8 GB VRAM `8152 MB`**, **CPU 16 threads lógicas** `processors="0-15"`, **Windows 11**, observação importante: **Resizable BAR estava DESLIGADO na BIOS** durante esses testes — `card memory the CPU maps supported=false`).

### Resumo Comparativo de Performance

| Versão / Engine | Config & Resolução | Estado do Hardware / SDKs | Picos em Menus / Cutscenes | Picos & Faixa em Gameplay | Observações dos Logs |
|---|---|---|---|---|---|
| **Rafx v1.x (Legado)** | `series-s` Medium (`1080to1440`, `FPS 30`) | `RAFX_FIRST_START_PRELOAD=0`, ReBAR OFF | — | `0.2 – 0.7 fps` (compilando `834` PSOs frias) | **`cardmeter` puro de GPU = `8.5–21.0 ms` (`9.5 ms` no fim)** — provando capacidade da RX 7600 para `30 FPS+` |
| **RafxBeta (`1920x1080`, Cap 60, FSR `2x`)** | `Series S`, `FSR` + `FG 2x` | FSR `4.1.2 / 3.1.6 / 2.3.4` + FG `3.1.6` + MVFG `4x` ativos | **Pico `61.0 fps`** (`60.0–61.0 fps`, `16.4–16.7 ms`) | *(teste focado em menus/shader prep)* | 6 PSOs `amdxc64` glass ignoradas ok; hit `0x887A0005` após `1861.2s` sob compilação em background; inspirou o fix de `UPSCALER_SCALE` |
| **RafxBeta (`1280x720`, Cap 30 — Sessão de 1 Hora!)** | `Series S` (`--stream-budget 2500`, `-skipToIIS`) | `88.710` PSOs prontas (`created_without_blob=0`), FSR `4.1.2` (`640x368 -> 1280x720`), `7.293` entradas DStorage, ReBAR OFF | **Pico `30.8 fps`** (`30.0–30.8 fps`, `32.5–33.4 ms`) | **Áreas leves (`~1.5k–3.6k draws`): `26.4 – 30.8 fps`** · **Médio (`~4k–6.5k`): `19.0 – 26.2 fps`** · **Cidade densa (`7k–10.784 draws`): `12.0 – 19.9 fps`** | Sessão completa de **`3653.9s` (1h00m53s) sem crash (`exit code: 0`)**; quedas breves para `7.3–11.8 fps` em spikes de streaming/CPU (`preparing` até `62.6 ms`) |
| **RafxBeta (`1280x720`, Cap 30 — Pós-cache DStorage)** | `Series S` (`--stream-budget 2500`) | `88.752` PSOs em fila, `14.615` entradas DStorage (`1.743 MB`) | **Pico `30.3 fps`** (`30.0–30.3 fps`) | *(sessão encerrada no loading estendido de `135.3s`)* | Confirmou estabilidade de inicialização com FSR `4.1.2` + `MVFG 4x` |

### O que Descobrimos nos Logs AMD
- **Loading longo vs Tela Preta:** O aparente "travamento em tela preta" após o ajuste na versão AMD era apenas tempo estendido de loading/streaming inicial — com `dstorage` populado e paciência no boot, o mundo abre e a RX 7600 sustentou **mais de 1 hora contínua sem crash (`exit code: 0`)**.
- **Impacto do Resizable BAR (SAM) desligado:** Nos logs da RX 7600, aparece explicitamente o alerta `the CPU cannot map the card's memory: Resizable BAR is off in the BIOS`. Sem ReBAR, o custo de `preparing` na CPU dispara (chegando a `20–62 ms` em cidade densa de `7k–10k draws/frame`). **Ativar Above 4G Decoding + Resizable BAR / Smart Access Memory na BIOS** é altamente recomendado antes de jogar.
- **Motivo do novo lote de otimizações (`rafxAMDBeta`):** Os gargalos vistos nos `preparing` de `15–62 ms` na RX 7600 foram exatamente o que motivou adicionar `RAFXBETA_OPT_TEX_WORKERS` (múltiplas threads de detile), `RAFXBETA_OPT_UNWATCHED_DIRTY` (dirty diff), `RAFXBETA_OPT_RELAX_SWEEP_SETTLE` (sweep relaxado) e o prune de `draw.rs` nesta árvore.
- **Bug cosmético conhecido no overlay:** Assim como na NVIDIA, GPUs de 8 GB podem mostrar `VRAM 6.6 GB` e `GPU 100%` no overlay visual mesmo quando apenas o contador de **FPS** reflete a taxa real.

---

## Configuração Recomendada (AMD Radeon RX 7600 / 8–12 GB)

| Ajuste | Valor Recomendado (`Aba 4. Beta`) | Por quê? |
|---|---|---|
| **BIOS / Sistema** | **Ativar Resizable BAR (SAM)** + Driver Adrenalin recente | Libera upload direto CPU -> VRAM e reduz gargalo de `preparing` |
| **Console** | `Series S` | Indispensável em placas de 8 GB VRAM |
| **Stream Budget (`--stream-budget`)** | `2500` | Evita estouro dos 8 GB durante exploração em cidade densa |
| **Resolução** | `1280x720` (ou `1920x1080` com FSR `Performance`/`Balanced`) | Segura `25–30.8 fps` em boa parte do mapa na RX 7600 |
| **Upscaler / Escala** | `FSR` (`Quality` em `720p` ou `Performance` em `1080p`) | Usa `amd_fidelityfx_upscaler_dx12.dll` (`4.1.2`) sem passar pelo FSR4 Xbox quebrado |
| **Frame Generation** | `Off` (cap `30` puro) ou `2x` (`FSR 3.1.6`) | Teste `2x` após o mundo estabilizar; `30 FPS` sem FG reduz pressão de VRAM |
| **Pipeline Wait (`RAFXBETA_PIPELINE_WAIT_MS`)** | `8` ms (`8 ms (Opt.)`) | Evita engasgos fortes ao criar pipelines novas enquanto dirige |

---

## Como Usar (Guia Rápido)

1. Tenha o dump legal do jogo em uma pasta separada (`game_scarlett_master.exe` + `.rpf`).
2. Abra o **`rafx.exe`** (ou compile seguindo a seção abaixo).
3. Na aba **`3. Downloads & Pasta`** ou **`4. Beta (Instável)`**, clique para baixar o **AMD FidelityFX (FSR)** e (se estiver no Windows 10) o **D3D12 Agility SDK `1.620.2`**.
   - Caso tenha atualizado de versão antiga, garanta que `amd_fidelityfx_upscaler_dx12.dll` esteja na pasta `fsr` (o card **`AMD FidelityFX FSR (Beta)` -> `Baixar para RafxBeta`** / **`Reinstalar na Pasta Beta`** já faz isso automaticamente nesta build).
4. Aponte **`Procurar...`** / **`Auto-Detectar`** para `game_scarlett_master.exe`.
5. Rode **`Pré-compilar Beta`** na primeira execução.
6. Clique em **`Jogar Beta (v1.1.6)`** (ou **`Abrir Americas | Rafx`** para o modo clássico).

### Atalhos no Jogo
- **Engine Estável (`Rafx`):** **`F1`** (menu), **`F3`** (painel), **`F8`** (centralizar câmera de veículo), **`F9`** (mouse camera).
- **Engine Beta (`RafxBeta`):** **`F10`** (menu completo + idioma + controles + FSR/MVFG + perf overlay).

---

## Compilação a partir do Código-Fonte

Requisitos no Windows:
- **Rust toolchain (`stable-x86_64-pc-windows-msvc`)**
- **Visual Studio 2022 / Build Tools (C++ MSVC)** + **Windows 10/11 SDK**

```powershell
# 1. Compilar a engine Beta isolada com todas as otimizações AMD (beta\target\release\rafxbeta.exe)
cargo build --release --manifest-path .\beta\Cargo.toml

# 2. Compilar o launcher Dark Roxo Cute (embute rafxbeta.exe + beta\shaders\replace + rafx.ico)
cargo build --release -p rafx --bin rafx
```

O executável unificado será gerado em `target\release\rafx.exe`.

> **Dica de testes A/B em AMD:** Todas as novas flags de otimização ligam por padrão e podem ser desligadas via variável de ambiente sem recompilar: `RAFXBETA_OPT_TEX_WORKERS=0`, `RAFXBETA_OPT_UNWATCHED_DIRTY=0`, `RAFXBETA_OPT_RELAX_SWEEP_SETTLE=0`.

---

## Estrutura do Repositório

- `apps/rafx/` — Executável unificado: runtime clássico + Launcher Win32 Dark Roxo + aba `4. Beta (Instável)` (`beta.rs`, `beta_tab.rs`, `build.rs` com `rafx.ico` Neon Kuromi e verificação estrita do pacote FSR).
- `crates/rafx-*/` — Crates do runtime clássico (`rafx-core`, `rafx-loader`, `rafx-hle`, `rafx-gpu`, `rafx-shader`, `rafx-formats`, `rafx-game`, `rafx-xdk`).
- `beta/` — Workspace isolado do `RafxBeta` (`v1.1.6`) com multi-worker detile, dirty-range diffing, relaxed sweep settle, workarounds `amdxc64`, suporte completo a presets do `RAFXBETA_UPSCALER_SCALE` e shaders de substituição (`beta/shaders/replace/`).
- `scripts/` — Scripts de download oficial (`get-amd-fsr.ps1` v2.4.0 com `upscaler_dx12.dll`, `get-d3d12.ps1`, etc.) e telemetria.
- `docs/` — Logo oficial Neon Kuromi (`docs/rafx-logo.png`), documentação e política de ativos ([docs/asset-policy.md](docs/asset-policy.md)).
