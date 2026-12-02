# 逐帧动画动作制作与集成指南（Codex ImageGen GIF → 512×512 精灵图集）

本文档沉淀了 `flash-pinyin-workout` 中**「俯卧撑（`pushup`）」完整逐帧动画**从生成、校验、烘焙到集成进 Flash Pinyin WASM + WGSL 主题的完整可复用流程。后续将 **哑铃弯举（`curl`）**、**过顶推举（`press`）**、**展示造型（`flex`）** 或其他新健身动作升级为真逐帧动画时，可直接按本指南操作。

---

## 一、为什么采用「9 帧精灵表 + 16 步往返循环」

相比单张静图配合 WGSL UV 形变，真逐帧精灵动画具有明显优势：
- **真实肢体形变与透视变化**：屈肘角度、肩背起伏、面部发力表情变化与汗珠弹出均由画面原生绘制，毫无拉伸失真；
- **像素级锁死锚点**：双手掌心与双脚鞋尖全帧固定在同一水平基准线上，贴在候选条顶边做动作完全不漂移、不悬空；
- **零额外运行时开销**：所有 9 帧打包进单张 `512 × 512` 预乘 RGBA 纹理，运行时仅通过 WGSL UV 偏移切帧，金属 GPU 端到端仍保持 **`~0.40 ms/帧`**（60 FPS 预算的 2.4%）。

### 沙箱预算与四动作全动画容量核算

Flash Pinyin 普通 WASM 主题（`flash_pinyin_theme_abi` v1）核心硬限制：
- `.wasm` 体积上限：`4.00 MiB`
- 宿主已注册纹理总未压缩字节数上限 `MAX_REGISTERED_IMAGE_BYTES`：`4.00 MiB`（单张最大 `512 × 512`）
- 单帧执行 Fuel 上限：`4,000,000`

| 动作形态 | 单图集尺寸 | 单张 GPU 占用 | 压缩后 `.rle` 约占 | 说明 |
| --- | --- | --- | --- | --- |
| 静图 2.5D 图集（1 主图 + 权重图 + 2 表情） | `512 × 384` | `0.75 MiB` | `~360 KiB` | 适合基础待机/过渡 |
| **3×3 逐帧精灵表（9 帧，单帧 `170 × 170`）** | `512 × 512` | **`1.00 MiB`** | **`~335 KiB`** | 16 步往返循环，单帧 `170px` 超过 2x Retina 实绘尺寸（`78pt = 156px`） |

> **关键结论**：本主题共有 4 个核心姿势（`curl` / `press` / `pushup` / `flex`）。即便**全部 4 个动作都升级为 `512 × 512` 的 9 帧精灵表**，总 GPU 占用也恰好为 `4 × 1.00 MiB = 4.00 MiB`，刚好卡在上限内且 `.wasm` 总体积仅约 `1.5 ~ 1.7 MiB`！
> 若未来扩展到 **5 个及以上动作**，可将单张精灵表尺寸微调为 `450 × 450`（3×3，单帧 `150 × 150`，单张 `0.77 MiB`，5 张共 `3.86 MiB < 4.00 MiB`）。

---

## 二、端到端制作流程（SOP）

```text
参考原画 (art/pose_<name>.png)
   │
   ▼  Step 1: Codex CLI (--enable image_generation --enable image_generation_animation)
循环 GIF (art/<name>_anim.gif，16 帧 / 9 唯一关键动作，基准线锁死)
   │
   ▼  Step 2: scripts/bake-workout-atlas.py
512×512 3×3 预乘精灵表 (assets/pose_<name>.rle + dist/debug_inspect_<name>_sheet.png)
   │
   ▼  Step 3: WGSL UV 采样 + rig.rs 往返时钟 + lib.rs CPU 回退
Rust WASM 主题 (target/wasm32-unknown-unknown/release/flash_pinyin_workout.wasm)
   │
   ▼  Step 4: ./scripts/dev.sh --all + 预览抽帧目检
沙箱校验通过 + 120 帧性能压测 + 深浅色实机视觉验收 + 热安装激活
```

---

## 三、Step 1：用 Codex `imagegen` 生成完整循环 GIF

前置要求：本机已安装支持 `image_generation` 与 `image_generation_animation` 的 `codex` CLI（实测 `codex-cli 0.172.0`）。

### 标准调用命令模板

> **注意**：`codex exec` 的 `-i <FILE>...` 参数是贪婪变长的，Prompt **必须通过 stdin（`- <<'EOF'`）传入**，不要直接跟在 `-i` 路径后面。

```sh
codex exec \
  --enable image_generation \
  --enable image_generation_animation \
  --skip-git-repo-check \
  -s workspace-write \
  -C /Volumes/developer/flash-pinyin-workout \
  -i /Volumes/developer/flash-pinyin-workout/art/pose_<NAME>.png \
  - <<'EOF'
Use the built-in image_gen tool (with GIF / animation output enabled) to generate a smooth, complete looping animated GIF of this exact cartoon-anime chibi muscle character doing <EXERCISE_DESCRIPTION>:
- Cycle: <START_POSE> -> <MID_MOTION> -> <PEAK_EFFORT_POSE_WITH_EXPRESSION_OR_EFFECTS> -> smooth return to start, seamless loop (9 unique progressive frames ping-ponged into a 16-frame loop).
- Keep 100% consistent character design from the attached reference image: exact same spiky dark hair, bright orange-red headband, cute simplified cartoon-anime chibi proportions, bold dark outlines, clean flat cel shading, black wristbands, black athletic shorts, orange-and-white mini sneakers.
- Pure solid white background (or transparent background if supported) with generous margin on all sides and NO drawn floor line, NO camera shake, NO panning.
- Keep both sneakers (and any ground contact points) anchored firmly on the exact same invisible horizontal ground baseline across every frame.
- Copy/save the resulting GIF file to /Volumes/developer/flash-pinyin-workout/art/<NAME>_anim.gif and report its path, resolution, and frame count.
EOF
```

### 后续 3 个动作的推荐 Prompt 动作描述

| 动作 ID | 参考原画 | `<EXERCISE_DESCRIPTION>` 与循环关键帧要点 |
| --- | --- | --- |
| `curl`（哑铃弯举） | `art/pose_curl.png` | 双脚鞋底全程锁死底边；从双臂自然垂持哑铃（或一上一下）→ 右/左臂交替强力弯举到肩前、二头肌鼓起发力微眯眼 → 顺滑交替回落，配合 1~2 颗小动感线或微汗 |
| `press`（过顶推举） | `art/pose_press.png` | 双脚鞋底全程锁死底边；从双哑铃齐肩蓄力微屈膝 → 发力向上推举过头顶、双臂伸直、头顶弹出轻快漫画发力线 `\|/` 与自信大笑 → 顺滑回落至肩部 |
| `flex`（展示造型） | `art/pose_flex.png` | 双脚扎马步锁死底边；从双拳微收蓄力吸气 → 双臂猛然展开摆出正面双肱二头肌顶峰收缩造型、胸肩外扩、露齿灿烂大笑、四周金色四角闪星 `✦` 逐帧绽放闪烁 |

### 生成后自动质量检查（必做）

Codex 生成完成后，确认以下 5 项均满足（否则让其定向重调）：
1. **帧数与循环结构**：`16` 帧（前 `9` 帧单调递进 `0..8`，后 `7` 帧对称回程 `7..1`），无限循环；
2. **底边锚点零抖动**：所有接触点（双鞋底或双掌+双鞋尖）在每一帧的最低深色描边像素均严格对齐到同一 `y` 行；
3. **纯白底无杂色、无地面线**：外部背景全为纯白 `#FFFFFF`，且未手绘黑色地面横线；
4. **四周留白充足**：人物及哑铃/闪星距四边均有 ≥ 40px 留白，无任何裁切；
5. **角色一致性**：发带颜色、发型、描边粗细、短裤、护腕与球鞋均与 `art/pose_*.png` 完全一致。

---

## 四、Step 2：烘焙为 `512 × 512` 3×3 精灵图集

项目中的烘焙脚本 [scripts/bake-workout-atlas.py](file:///Volumes/developer/flash-pinyin-workout/scripts/bake-workout-atlas.py) 已内置 `bake_pushup_gif_atlas(...)` 管线，其核心步骤包括：

1. **提取 9 个唯一关键帧（`frames 0..8`）**：利用对称往返循环，只存 9 帧即可还原 16 步顺滑动画，直接省下 44% 图集面积；
2. **统一去底与白色保护区（`matte_rgb_array`）**：
   - 外部四边洪泛抠除纯白背景 + 2px 软边抗锯齿与白边色污染反解；
   - 自动清理手臂/哑铃与躯干围成的**封闭白色镂空三角**，同时精准保护白色短袜、鞋头、眼部高光与露齿笑容不被误抠；
3. **跨帧共享锚点裁切（双脚水平中点 + 零抖动）**：
   - **仅从第 0 帧计算一次**底边落点 `shared_y1`；站姿动作按**双鞋水平中点**（底部 55px 区域）计算 `shared_cx`，避免不对称哑铃导致切换动作时人物左右偏移；随后 9 帧全部复用同一个 `(src_x0, src_y0, gif_crop_px)` 窗口裁切；
4. **主角色等身高归一化原则（关键！）**：
   - **严禁按各动作的「含器械总外接框」直接缩满瓦片**——否则过顶推举时因高举哑铃占满高度，人物本体会明显缩水变矮；
   - 正确做法是按**主角色本体净身高（发顶 → 鞋底，约 `124px / 170px`）**与**发带宽度（俯卧撑按头宽对齐）**分别标定 `ANIM_GIF_CROP_PX`（例如 `curl=563`、`press=436`、`pushup=571`、`flex=555`），并在瓦片顶部统一预留约 `27%` 透明举高空间；
   - 这样切换 `弯举 → 推举 → 俯卧撑 → 展示造型` 时，主角色身高与头身比始终 100% 恒定，高举的哑铃自然伸入头顶透明留白区而不裁切、不缩放人物。
5. **打包为 `512 × 512` 3×3 预乘 RGBA + `FMR1` u32-RLE**：
   - 每帧缩放至 `170 × 170`（`3 × 170 = 510 ≤ 512`），按行优先排布在 `(col * 170, row * 170)`；
   - 输出 `assets/pose_<name>.rle` 与深色棋盘格质检图 `dist/debug_inspect_<name>_sheet.png`（自带橙色水平基准线，一眼核对 9 帧底边对齐与抠图边缘）。

### 零代码改动扩展其余动作（已泛化完成）

当前 `scripts/bake-workout-atlas.py`、`src/atlas.rs`、`src/rig.rs`、`src/workout.wgsl` 与 `src/lib.rs` **已全面泛化**，且本仓库全部 4 个核心姿势（`curl_anim.gif`、`press_anim.gif`、`pushup_anim.gif`、`flex_anim.gif`）均已完成真逐帧精灵表升级（4 张 `512 × 512` 合计恰好 `4.00 MiB / 4.00 MiB` GPU 预算）。后续如需替换任一动作，只需更新对应的 `art/<pose>_anim.gif` 并重跑 `bake-workout-atlas.py`，无需修改任何 Rust 或 WGSL 代码。

运行烘焙并目检 QA 图：

```sh
cd /Volumes/developer/flash-pinyin-workout
python3 scripts/bake-workout-atlas.py
# 打开查看 dist/debug_inspect_pushup_sheet.png（确认无白边、无白洞、9 帧齐平橙线）
```

---

## 五、Step 3：WGSL 着色器、状态机与 CPU 回退集成

### 1. 状态机往返缓动帧索引（[src/rig.rs](file:///Volumes/developer/flash-pinyin-workout/src/rig.rs)）

使用单调递增的 `rep_clock` 驱动余弦往返曲线，天然在**动作起点（帧 0）和顶峰/贴地点（帧 8）产生自然的缓动停顿**，且打字加速时绝不出现相位跳变：

```rust
// 待机匀速循环，打字时 self.tempo 平滑加速至最高 2.65x
self.rep_clock += dt * base_hz * self.tempo;
let anim_u = (0.5 - 0.5 * self.rep_clock.cos()).clamp(0.0, 1.0);
let frame_idx = anim_u * ((PUSHUP_FRAME_COUNT - 1) as f32); // 0.0 ..= 8.0
```

### 2. WGSL 3×3 精灵表采样（[src/workout.wgsl](file:///Volumes/developer/flash-pinyin-workout/src/workout.wgsl)）

```wgsl
fn sample_pushup_frame(p: vec2<f32>, frame_idx: f32) -> vec4<f32> {
    if (p.x < 0.008 || p.x > 0.992 || p.y < 0.008 || p.y > 0.992) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let f = clamp(floor(frame_idx + 0.5), 0.0, 8.0);
    let row = floor(f / 3.0);
    let col = f - row * 3.0;
    let tile_uv = 170.0 / 512.0;
    // 内缩 1.2% 采样范围，彻底杜绝双线性过滤导致的相邻瓦片边缘渗色
    let c = clamp(p, vec2<f32>(0.012, 0.012), vec2<f32>(0.988, 0.988));
    let uv = vec2<f32>((col + c.x) * tile_uv, (row + c.y) * tile_uv);
    return flash_pinyin_sample_image(uv);
}
```

渲染分支中仍可保留：
- 底部锚定（`ground_v = 0.979`）的切姿弹性挤压拉伸（`pop_squash`）；
- 高能/展示态外发光轮廓（`aura`）与深浅桌面自适应边缘光（`rim_strength`）。

### 3. CPU 回退路径同步（[src/lib.rs](file:///Volumes/developer/flash-pinyin-workout/src/lib.rs)）

当宿主运行于无 GPU 的 CPU 模式时，同样按当前 `frame_idx` 计算 `(col * 170, row * 170, 170, 170)` 裁剪传给 `canvas.draw_sprites(...)`，确保 CPU 与 Metal GPU 双端均播放完整逐帧动画。

### 4. 单测守卫（[src/atlas.rs](file:///Volumes/developer/flash-pinyin-workout/src/atlas.rs)）

在 `all_four_baked_atlases_decode_cleanly_within_gpu_budget` 单元测试中校验每个图集的解码尺寸、非透明像素数及总 GPU 字节数严格 `<= 4 * 1024 * 1024`，防止后续新增动画图集意外超限。

---

## 六、Step 4：自动化验证、视觉抽帧目检与热安装

```sh
# 1. 一键执行：原生单测 + WASM Release 编译 + 沙箱 ABI/WGSL 校验 + 深浅动图预览 + 120 帧基准 + 热安装激活
./scripts/dev.sh --all

# 2. 单独锁定该动作在真实输入法中观察手感与节奏
flash-pinyin-cli theme param set --id flash-pinyin-workout pose_mode=pushup

# 3. 验收完毕切回自动轮换模式
flash-pinyin-cli theme param set --id flash-pinyin-workout pose_mode=auto
```

### 离线预览抽帧质检脚本（可选）

可将 `dist/previews/flash-pinyin-workout-{dark,light}.webp` 中对应动作时段的连续帧拼成竖条图，逐帧核对深浅背景贴合度与动作连贯性：

```sh
python3 -c '
from PIL import Image
for scene in ("dark", "light"):
    im = Image.open(f"dist/previews/flash-pinyin-workout-{scene}.webp")
    picks = [30, 34, 38, 42]  # 按实际切姿帧号调整
    w, h = im.size
    strip = Image.new("RGBA", (w, h * len(picks)), (0, 0, 0, 0))
    for i, f in enumerate(picks):
        im.seek(min(im.n_frames - 1, f))
        strip.paste(im.convert("RGBA"), (0, i * h))
    strip.save(f"dist/inspect_{scene}_frames.png")
'
```

---

## 七、常见问题与避坑清单

1. **`codex exec -i img.png "prompt"` 报 `No prompt provided`**：`-i` 接收多个文件路径，必须改用 `- <<'EOF' ... EOF` 从标准输入传递 Prompt。
2. **深色桌面下出现封闭白三角**：哑铃或手臂贴近身体时外边界洪泛进不去，检查 `matte_rgb_array` 的内部纯白连通域清理逻辑与白色保护区（短袜、球鞋、牙齿）阈值。
3. **切帧时人物左右晃动或脚底上下跳**：切勿每帧独立算 bbox 居中；必须统一复用第 0 帧的 `(shared_cx, shared_y1)` 裁切窗口。
4. **瓦片边缘出现 1px 细线渗色**：确保 `tile_uv = 170.0 / 512.0` 且采样前将本地 UV 钳制在 `[0.012, 0.988]`，同时每帧角色四周保留透明安全边距。
5. **总纹理超 `4 MiB` 导致后切换姿势不显示**：`flash-pinyin` 宿主在超过 `MAX_REGISTERED_IMAGE_BYTES` 时 `register_image` 返回 `false`；务必跑 `cargo test` 守住 `<= 4.00 MiB` 红线。
