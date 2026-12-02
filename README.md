# Flash Pinyin Workout（闪电健身 · 迷你猛男）

一个独立的 **Flash Pinyin（闪电拼音）** WASM 动态主题仓库：一位小巧可爱的简化卡通动漫（Q 版）肌肉小人站在候选条顶边持续撸铁锻炼，随着你的打字节奏加速并在「哑铃弯举 / 过顶推举 / 俯卧撑」之间自动切换动作，在上屏、连击或点击互动时触发金色闪星「双肱二头肌展示造型」！

## 特性一览

- **顶部迷你卡通动漫肌肉小人（参考 `flash-mascot` 2.5D 看板娘技术架构）**：
  - **全套 4 组 `512×512` 9 帧（16 步往返循环）真逐帧精灵图集**（全部由 Codex `image_generation_animation` 生成：`art/{curl,press,pushup,flex}_anim.gif`，4 套常驻 GPU 恰好 **`4.00 MiB / 4.00 MiB`** 满配上限，零驱逐、切姿 0 Fuel）
  - 单 Pass 60 FPS WGSL 着色器（`src/workout.wgsl`）+ CPU 双端逐帧播放：
    - **哑铃弯举（真逐帧动画）**：双脚像素级锁死候选条顶边，左右手平滑交替弯举至肩前并露齿微汗发力
    - **过顶推举（真逐帧动画）**：双哑铃从齐肩蓄力一路推举至头顶锁直，顶峰弹出漫画发力线 `\|/`
    - **俯卧撑（真逐帧动画）**：双手与脚尖像素级锚定候选条顶边，完整演绎直臂撑起 → 屈肘下压 → 贴地爆汗 → 强力推起
    - **展示造型（真逐帧动画）**：收拳蓄力 → 展开双臂摆出正面双肱二头肌顶峰造型 + 灿烂大笑 + 金色闪星 `✦` 逐帧绽放，叠加金色外发光与肌肉扫光
  - 像素对齐自然眨眼与开心笑眼表情无缝融合，完整适配 macOS 深色/浅色桌面
- **打字驱动切姿与轻互动**：
  - 静止时保持稳健节奏持续锻炼；打字时自动提速，每输入 `switch_keys`（默认 4）键弹性切换下一组锻炼动作，三组练完自动展示造型
  - 词组上屏、14 连击里程碑或点击小人身体也会立即触发「展示造型」
  - 非抢焦点击：点小人头部/发带立即换动作、点身体立刻秀造型、悬停点右下迷你 `💪` 角标查看累计撸铁与展示次数（持久化至 `save.bin`）
  - 零依赖合成轻快铁片按键音、切姿弹跳音、上屏展示闪星和弦

## 构建、验证与安装

前置要求：已安装 Rust `wasm32-unknown-unknown` 目标以及 `flash-pinyin-cli`。

```sh
# 1. 确保已安装 WASM 编译目标
rustup target add wasm32-unknown-unknown

# 2. 编译、沙箱验证并直接安装激活到闪电拼音
./scripts/dev.sh --install

# 或一次性执行单测、验证、深浅双色动图预览、性能基准与安装
./scripts/dev.sh --all
```

## 可调主题参数

```sh
# 查看所有支持的参数
flash-pinyin-cli theme param list --id flash-pinyin-workout --pretty

# 调整小人尺寸与顶部位置（right | center | left）
flash-pinyin-cli theme param set --id flash-pinyin-workout mascot_scale=0.9 mascot_align=center

# 锁定单个动作便于欣赏（auto | curl | press | pushup | flex）
flash-pinyin-cli theme param set --id flash-pinyin-workout pose_mode=pushup

# 调整切姿频率、动效幅度与配色（ember | system | crimson | cyan）
flash-pinyin-cli theme param set --id flash-pinyin-workout switch_keys=6 accent_style=ember
```

## 自定义原画与逐帧动画二次烘焙

如需替换静态原画或使用 Codex `image_generation_animation` 为其余动作（弯举 / 推举 / 展示造型等）制作完整逐帧循环 GIF 并集成到主题中，请直接参考完整流水线文档：

- [docs/animated-pose-pipeline.md](docs/animated-pose-pipeline.md)

更新原画或 `art/*_anim.gif` 后执行：

```sh
python3 scripts/bake-workout-atlas.py
./scripts/dev.sh --install
```
