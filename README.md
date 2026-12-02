# Flash Pinyin Workout（闪电健身 · 迷你猛男）

[![Build WASM](https://github.com/shuoli84/flash-pinyin-workout/actions/workflows/build-wasm.yml/badge.svg)](https://github.com/shuoli84/flash-pinyin-workout/actions/workflows/build-wasm.yml)
[![flash-pinyin-theme-sdk](https://img.shields.io/crates/v/flash-pinyin-theme-sdk?label=flash-pinyin-theme-sdk)](https://crates.io/crates/flash-pinyin-theme-sdk)

一个使用 **Rust + WebAssembly + WGSL** 编写的独立 **[Flash Pinyin（闪电拼音）](https://flash-pinyin.shuo23333.app)** 动态主题参考示例仓库，直接基于已发布到 crates.io 的 [`flash-pinyin-theme-sdk`](https://crates.io/crates/flash-pinyin-theme-sdk) 构建。

一位小巧可爱的卡通动漫（Q 版）肌肉小人站在候选条顶边持续撸铁锻炼：随着你的打字节奏实时提速并在 **「哑铃弯举 → 过顶推举 → 俯卧撑」** 之间切换动作，三组练完或词组上屏、连击、点击互动时自动触发金色闪星 **「健美展示造型」**！

> 本仓库完全独立可构建，适合作为 **「如何用 Rust 从零开发一个带动画、自定义 WGSL 着色器、合成音效、持久化存档与热调参数的 Flash Pinyin WASM 主题」** 的完整参考模板。

## 实机预览（深色 / 浅色模式）

| 深色桌面 | 浅色桌面 |
| :---: | :---: |
| ![Dark Preview](docs/preview-dark.webp) | ![Light Preview](docs/preview-light.webp) |

### 全套 4 组 16 步真逐帧循环动作

| 哑铃弯举 (`curl`) | 过顶推举 (`press`) | 俯卧撑 (`pushup`) | 展示造型 (`flex`) |
| :---: | :---: | :---: | :---: |
| <img src="art/curl_anim.gif" width="150" /> | <img src="art/press_anim.gif" width="150" /> | <img src="art/pushup_anim.gif" width="150" /> | <img src="art/flex_anim.gif" width="150" /> |

---

## 核心技术特性

- **全套 4 组 `512 × 512` 9 帧（16 步往返循环）真逐帧精灵图集**：
  - 4 套图集总 GPU 显存占用恰好 **`4.00 MiB / 4.00 MiB`**（满配常驻宿主纹理缓存，零驱逐、切姿 0 Fuel）
  - 经主角色净身高（发顶 → 鞋底）+ 发带头宽 + 双鞋水平中点严格归一化，切换动作与高举哑铃时主角色身高与站位纹丝不动
  - 采用零依赖单遍 `FMR1` u32-RLE 压缩，最终 Release `.wasm` 体积仅 **`~1.12 MiB`**（上限 `4 MiB`）
- **单 Pass 60 FPS WGSL 着色器（`src/workout.wgsl`）+ CPU 回退双端同步**：
  - 3×3 精灵表无渗色 UV 采样 + 底部锚定切姿弹性挤压拉伸（Squash & Stretch）
  - 展示造型金色外发光轮廓（Aura）、斜向肌肉高光扫光与深浅桌面自适应边缘光
  - Metal GPU 实测端到端渲染平均 **`~0.38 ms/帧`**（WASM 侧仅 `~10 µs`），无 GPU 环境自动回退 `draw_sprites` 逐帧播放
- **完整的 Flash Pinyin Theme ABI v1 能力示范**：
  - `BackdropSpec::CustomTransparent` 透明异形窗口 + 固定卡宽防抖布局（完整支持横向紧凑、竖排列表、3 列展开模式与精确 `HitRegion`）
  - 非抢焦轻互动（`HitTarget::Custom`）：点头部立即换动作、点身体立刻秀造型、悬停点迷你 `💪` 角标查看持久化累计数据（`save.bin`）
  - 零外部音频文件：纯 Rust 程序化合成铁片按键音、切姿弹跳音、上屏展示闪星和弦
  - `SYSTEM_METRICS` 硬件遥测彩蛋（高 CPU 温度飘汗 / 深夜加练提醒）与 9 项可热调主题参数（`params_schema`）

---

## 项目结构（Rust 主题开发导览）

```text
flash-pinyin-workout/
├── Cargo.toml                     # 独立 cdylib WASM 工程，依赖 flash-pinyin-theme-sdk（opt-level = 3）
├── build.rs                       # 将烘焙图集与元数据注入 OUT_DIR，支持环境变量覆盖主题信息
├── src/
│   ├── lib.rs                     # ThemePlugin 主入口：metadata / params_schema / preedit_style / on_event / fit_capacity / layout / render
│   ├── atlas.rs                   # 零依赖 FMR1 u32-RLE 解码器、按需懒加载上传 GPU 纹理与 4 MiB 预算单测
│   ├── atlas_meta.rs              # 烘焙脚本自动生成的图集与角色元数据常量
│   ├── rig.rs                     # 持续锻炼节奏时钟、打字切姿与展示造型状态机、二阶弹簧物理、save.bin 存档
│   ├── workout.wgsl               # 符合 naga / Metal / GLES3 沙箱规范的单 Pass 片段着色器
│   └── audio.rs                   # 零资源体积 PCM 合成健身音效
├── scripts/
│   ├── bake-workout-atlas.py      # GIF/PNG 扣底去白洞、等身高归一化、打包 512×512 FMR1 RLE 精灵表
│   └── dev.sh                     # 一键单测、WASM 编译、ABI/WGSL 沙箱校验、动图预览、性能基准与热安装
├── art/                           # 4 套静态参考原画 PNG 与 4 套 16 帧循环动画 GIF
├── assets/                        # 烘焙产物 pose_{curl,press,pushup,flex}.rle
└── docs/
    └── animated-pose-pipeline.md  # 完整逐帧动作制作、等身高对齐与集成 SOP 文档
```

---

## 快速构建与安装

前置要求：已安装 Rust（含 `wasm32-unknown-unknown` 目标）以及 `flash-pinyin-cli`。

```sh
# 1. 添加 WASM 编译目标
rustup target add wasm32-unknown-unknown

# 2. 编译、沙箱验证并安装激活到闪电拼音
./scripts/dev.sh --install

# 或一次性执行：原生单测 + WASM 编译 + 沙箱校验 + 深浅动图预览 + 120 帧基准 + 热安装
./scripts/dev.sh --all
```

---

## 实时可调主题参数

安装后可通过 `flash-pinyin-cli theme param` 或闪电拼音主题中心热调整（即时生效，无需重启）：

```sh
# 查看全部 9 项参数定义
flash-pinyin-cli theme param list --id flash-pinyin-workout --pretty

# 调整小人尺寸与顶部位置（right | center | left）
flash-pinyin-cli theme param set --id flash-pinyin-workout mascot_scale=0.9 mascot_align=center

# 锁定单个动作便于欣赏（auto | curl | press | pushup | flex）
flash-pinyin-cli theme param set --id flash-pinyin-workout pose_mode=pushup

# 调整切姿频率、动效幅度与配色（ember | system | crimson | cyan）
flash-pinyin-cli theme param set --id flash-pinyin-workout switch_keys=4 accent_style=ember
```

---

## 二次开发与自定义动作烘焙

如果你想基于本仓库替换为自己的角色或新增逐帧动作，请直接阅读完整流程文档：

- [docs/animated-pose-pipeline.md](docs/animated-pose-pipeline.md)

替换 `art/*_anim.gif` 后只需重新烘焙并热安装（无需修改任何 Rust 或 WGSL 代码）：

```sh
python3 scripts/bake-workout-atlas.py
./scripts/dev.sh --install
```

## License

Dual-licensed under [MIT](LICENSE) or Apache-2.0.
