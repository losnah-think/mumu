<img align="right" width="80" src="web/public/mumu-avatar.png" alt="MUMU">

# MUMU

**[Open the procurement workflow](https://losnah-think.github.io/mumu/?example=procurement)** · [Checkout flowchart](https://losnah-think.github.io/mumu/?example=rules) · [Watch the 60-second demo](https://losnah-think.github.io/mumu/demo/) · [한국어](README.md) · [Draw with your agent](#mcp) · [Model APIs](#model-api) · [GitHub saves](#github-save) · [Codex and Claude Code](#agent-skill) · [Replay the CLI commands](#cli) · [17 diagram types](docs/language.md)

MUMU is an open-source diagram editor and [agent skill](skills/mumu/SKILL.md). Write a workflow one step per line. Rename a step on the canvas and the corresponding line changes in the source. The browser and CLI share a Rust engine for rendering and checking paths.

<a id="mcp"></a>

## Draw the flow while the agent writes the code

[![The flowchart grows each time the agent calls write_flow, and a step renamed on the canvas is saved to the same file](docs/mcp-demo.gif)](https://losnah-think.github.io/mumu/)

Register MUMU as an MCP server for your coding agent. Each time the agent adds a step in code it updates the `.flow` file in your project folder, and the open editor redraws the changed steps. Rename a step on the canvas and the same file is saved. The agent reads that change on its next turn.

```sh
curl -fsSL https://github.com/losnah-think/mumu/releases/latest/download/install.sh | sh
```

On macOS and Linux this installs to `~/.local/bin`. On Windows, download `mumu-x86_64-pc-windows-msvc.zip` from the [latest release](https://github.com/losnah-think/mumu/releases/latest) and put `mumu.exe` in a folder on your PATH. With Rust installed you can also run `cargo install --locked --git https://github.com/losnah-think/mumu --bin mumu`.

```sh
claude mcp add mumu -- mumu mcp
```

```sh
codex mcp add mumu -- mumu mcp
```

Then ask the agent:

> Implement the payment flow and draw it in MUMU as you go.

- When the agent calls `open_canvas`, the editor opens in your default browser. Documents are not sent to MUMU servers. The editor connects only to `127.0.0.1` on this device.
- Edits made in the connected editor are saved to the workspace file once the syntax is valid. The agent cannot overwrite a file until it has read those edits with `read_flow`.
- The agent has five tools: `get_canvas`, `read_flow`, `audit_flow`, `write_flow` and `open_canvas`. The tool reference and security rules are in the [MCP guide (Korean)](docs/mcp.md).

## Switch between 2D and 2.5D

[![An order from customer to payment, packing, delivery and arrival notice, drawn in 2.5D with illustrations](docs/delivery.svg)](https://losnah-think.github.io/mumu/?example=delivery)

[Open the delivery example](https://losnah-think.github.io/mumu/?example=delivery) · [Source](examples/easy/delivery.flow) · [All icon and logo names](docs/language.md#25d-보기와-일러스트-아이콘)

Press **2D** or **2.5D** at the top right of the canvas. Positions and connections stay the same. To turn a box into an illustration or a brand logo, select the node, choose a picture under **아이콘** and press **적용**. Both settings are saved in the source as `dimension 2.5d` and `icon delivery "truck"`.

## Open an n8n workflow

Open the [example JSON](examples/advanced/output-ports.json) in [MUMU](https://losnah-think.github.io/mumu/?edit) or run `mumu audit examples/advanced/output-ports.json showcase`. The IF label `T ×2 · F ×0` means two destinations on true and none on false. Expand **품질 검사 → 분기별 연결 확인** to inspect the destination IDs. MUMU imports node types and main connections locally, excluding credentials, code and settings. [Import limits and conversion instructions in Korean](docs/quality.md#n8n-파일에서-분기-확인하기).

## Try the interactive syntax guide

Open [the formula example](https://losnah-think.github.io/mumu/?guide=formula) and enter `80000` in the amount field (금액). The reviewer changes from team lead to staff. `IF` selects a label, while `=분기` draws both routes. **그림 보기** shows the diagram. Save the template with **.mumu 저장** before applying the generated Flow to a new page with **새 페이지에 적용**.

You can also [try a JavaScript object](https://losnah-think.github.io/mumu/?guide=js) or write strict JSON. Define `inputs`, compute `vars` and connect `steps` with `branches` and `next`. Use `links` for explicit connections. [Examples and field reference in Korean](docs/javascript.md). Templates are data. MUMU never executes JavaScript.

The [Korean syntax guide](docs/formulas.md) covers one-step-per-line workflows, formulas and typed inputs. The editor computes locally. The downloaded template keeps the defaults. Values shown in the resulting diagram also appear in the generated Flow.

```sh
mumu compile examples/formulas/purchase.mumu --vars examples/formulas/inputs.json -o purchase.flow
mumu render purchase.flow -o purchase.svg
```

## Who reviews a rejected expense after the fix?

[Open the four-stage approval example](https://losnah-think.github.io/mumu/?example=review) · [Editable source](examples/advanced/review.flow)

In this example, Finance sends a missing receipt back for correction. The team lead reviews the resubmission. If the director asks for a budget change, the corrected request goes to Finance instead.

Approval leaves the bottom vertex of the decision diamond. Rejection leaves a side vertex and leads to a correction. The return arrow enters a free side vertex or joins the incoming line just above the top vertex.

[![Four approval gates with separate return paths](docs/review.svg)](https://losnah-think.github.io/mumu/?example=review)

Try replacing `증빙 -> 팀장` with `증빙 -> 기안` in the editor. Watch the receipt correction return to the original author.

## What if 16 rejections lead back to one step?

In [supplier settlement](https://losnah-think.github.io/mumu/?example=settlement), an incorrect tax invoice triggers a replacement invoice. All 16 corrections lead to **정산서 작성** (prepare the settlement statement). [Settlement source](examples/advanced/settlement.flow)

The [14-stage data center expansion review](https://losnah-think.github.io/mumu/?example=capital) has **10 different destinations**. After a power capacity rejection, revise the server count and return to **사업팀장 결재** (team lead approval). After a cooling rejection, revise the floor plan and return to **시설 설계 심사** (design review). [Review source](examples/advanced/capital.flow)

**Dots mark joins. Arcs mark crossings.** Hover over a rejection line or tap it to highlight the entire route through correction and back to review. You can also select the line with Tab and press Enter or Space. Press Esc or click an empty area to clear the highlight.

## From CLI to checkout diagram

[![Watch one order take four different paths based on inventory and payment status](docs/branches.gif)](https://losnah-think.github.io/mumu/demo/)

**Download** · [Full demo, 60s MP4](https://github.com/losnah-think/mumu/releases/download/v0.1.0/MUMU-CLI-Branches-60s.mp4) · [Decisions only, 18s MP4](https://github.com/losnah-think/mumu/releases/download/v0.1.0/MUMU-Flowchart-18s.mp4) · [Source files and outputs, ZIP](https://github.com/losnah-think/mumu/releases/download/v0.1.0/MUMU-Branches-demo.zip)

## Who approves a ₩9.8M order? What about ₩12M?

[Open the 24-step workflow in Korean](https://losnah-think.github.io/mumu/?example=procurement) · [Editable source](examples/advanced/procurement.flow) · [Full diagram](docs/procurement.svg)

Assuming enough budget, both requests need the team lead’s approval. The **₩9.8M** order goes straight to the supplier. The **₩12M** order also needs a director’s approval. If the team lead rejects either request, follow the branch on the right to revise the quote and check the budget again.

[Install the skill](#agent-skill), then use `$mumu` in Codex or `/mumu` in Claude Code with this prompt.

> Diagram procurement from request to payment. Put over-budget requests on hold. If the team lead rejects a request, revise the quote and resubmit. At ₩10M or more, get director approval too. Cancel if the director declines. Replace and reinspect defective goods. Only pay when quantities and unit prices match across the purchase order, goods receipt and invoice. Otherwise ask for a corrected invoice and check again. Can any path reach payment without confirming receipt and matching the documents?

<details>
<summary>See the six decisions and three retry loops</summary>

[![Procurement workflow with two approval levels, a replacement loop and invoice corrections](docs/procurement.svg)](https://losnah-think.github.io/mumu/?example=procurement)

The three `cycle` notices identify where a revised quote, a replacement delivery and a corrected invoice rejoin the workflow.

</details>

## One order, four outcomes

A shopper orders two units. If the store reserves both and the card is declined, what happens to those units? [Open the flowchart](https://losnah-think.github.io/mumu/?example=rules) and follow `[declined]` from **Payment?**. The store releases both units before cancelling the order.

| Stock on hand | Next condition | Outcome |
| --- | --- | --- |
| Fewer than 2 | Backorders blocked | Tell the buyer the item is unavailable |
| Fewer than 2 | Backorders allowed | Queue a backorder |
| At least 2 | Payment declined | Release both units and cancel |
| At least 2 | Payment approved | Create the order and ship it |

The video animates real CLI output from a fictional store. The bracketed conditions label the arrows. MUMU checks the diagram structure. It does not evaluate those labels against live orders.

| Time | Open in the editor | What to look for | Source |
| --- | --- | --- | --- |
| 00–14s | [Architecture](https://losnah-think.github.io/mumu/?example=atlas) | 96 nodes and 132 connections | [atlas.flow](examples/commerce/atlas.flow) |
| 14–32s | [Checkout rules](https://losnah-think.github.io/mumu/?example=rules) | 3 decisions, 6 conditions and 4 outcomes | [rules.flow](examples/commerce/rules.flow) |
| 32–36s | [Sequence diagram](https://losnah-think.github.io/mumu/?example=checkout) | 8 participants and 13 messages on the approved path | [checkout.flow](examples/commerce/checkout.flow) |
| 36–40s | [Order ERD](https://losnah-think.github.io/mumu/?example=orders) | The order ID across 20 tables and 80 fields | [orders.flow](examples/commerce/orders.flow) |

At 40 seconds the CLI audits the flowchart and exports all four diagrams as editable pages in `system.drawio`.

### Break the checkout flow in one line

1. In the [checkout example](https://losnah-think.github.io/mumu/?example=rules), change line 28 from `pay -> create when "[approved]"` to `pay -> ship when "[approved]"`.
2. Look for **필수 절차 우회** (bypassed prerequisite) under **검토 결과** (Review). The line `require ship after create` requires an order to exist before shipping. The edited path goes straight from payment approval to shipping.
3. Restore `create` on line 28. All three diagnostics disappear. The [CLI](#cli) checks the same rule.

## Try a purchase approval

[Open the example](https://losnah-think.github.io/mumu/?example=approval) without installing anything, signing in or entering an API key. The interface is in Korean, and diagram labels can be in English.

```text
flow Purchase request:
    start Submit request
    Review budget
    if Approved? | Yes:
        Create order
    else No:
        Explain rejection
    end Close request
```

Both branches lead to **Close request**. To see how an edit travels back to the source, select **Review budget** in the diagram, change **노드 이름** (node name) to **Check remaining budget**, and click **적용** (Apply).

[![Rename Review budget on the canvas and watch line 3 update](docs/demo.gif)](https://losnah-think.github.io/mumu/?example=approval)

Use **내보내기** (Export) to save the editable `.flow` source or download an SVG. Save before closing the tab. The editor does not autosave.

**What happens after a rejection?** Compare [closing the request](https://losnah-think.github.io/mumu/?example=approval) with [revising and resubmitting it](https://losnah-think.github.io/mumu/?example=resubmit). In the second example, `goto request` sends the requester back to the start. MUMU flags the loop with `cycle` so you can check that it is intentional. Approval still leads to an exit.

<a id="model-api"></a>

## Draft a flowchart with a model

In the [editor](https://losnah-think.github.io/mumu/?edit), select **AI로 그리기** (Draw with AI) → **로컬** (Local). Your browser connects directly to an OpenAI-compatible API on this device. Basic editing and rendering work without a model or API key.

**[Open the locally generated order example](https://losnah-think.github.io/mumu/?example=local-order)** · [Flow source](examples/commerce/local-order.flow)

We ran the built-in Korean order prompt with `qwen2.5:3b`. Follow the two decisions to three outcomes. Low stock triggers a notice. After stock is reserved, an approved payment leads to shipment, while a failed payment releases the stock and cancels the order. Results can vary by model.

<details>
<summary>See the draft after adding it as a new page</summary>

[![Korean Flow source beside the rendered stock and payment decisions, with zero warnings.](docs/local-order.png)](https://losnah-think.github.io/mumu/?example=local-order)

</details>

**Run a dedicated local model.** Install [Ollama](https://ollama.com/download), clone the repository and run the [launcher](scripts/mumu-local.command) from the repository root.

```sh
bash scripts/mumu-local.command
```

The first run downloads `qwen2.5:3b` (about 1.9 GB) into `~/.ollama/mumu-models`. It listens only on `http://127.0.0.1:11435/v1` and disables Ollama cloud features. Once you see **MUMU ready**, keep the terminal open. Choose **AI로 그리기 → 로컬 → MUMU → 모델 조회 → 주문 예제 → 초안 생성**. Allow local network access for this site if the browser prompts you. Press Ctrl+C in the terminal to stop the dedicated instance. Your existing Ollama instance and models are unchanged.

| Local API | API base URL | Browser connection |
| --- | --- | --- |
| MUMU launcher | `http://127.0.0.1:11435/v1` | The [script](scripts/mumu-local.command) allows the hosted editor’s origin. |
| [Ollama](https://docs.ollama.com/faq) | `http://127.0.0.1:11434/v1` | For the hosted editor, set `OLLAMA_ORIGINS=https://losnah-think.github.io` before starting the server. |
| [LM Studio](https://lmstudio.ai/docs/cli/serve/server-start) | `http://127.0.0.1:1234/v1` | Enable CORS on the local server. Enter its API key if authentication is enabled. |

1. Load a **chat model**. Click **모델 조회** (List models) and choose its ID, or type the ID directly. Embedding models cannot generate a flowchart.
2. Click **주문 예제** (Order example) or describe your own steps and conditions. Click **초안 생성** (Generate draft).
3. Review the generated Flow source, conditions and exits. You can correct syntax errors in the dialog. Click **새 페이지로 추가** (Add as new page) to keep your existing pages and open the draft.

If the connection fails, check your browser’s local network permission and the CORS origin shown next to the model list button. For a local build, use the actual editor origin, such as `http://127.0.0.1:4310`. Keep the model server on loopback, allow only trusted origins and enable authentication if the server cannot restrict origins. Check the server’s logging and forwarding settings.

### Optional hosted models

Choose **OpenAI** or **Claude** and supply your own API key and chat model ID. Listing models sends the key. Generating a draft sends the key, model ID, prompt and Flow instructions. Each action requires separate confirmation and goes directly to the provider. The editor does not attach your open document. Provider retention policies and API charges may apply.

Browser extensions can [expose API keys](https://help.openai.com/en/articles/5112595-best-practices-for-api-key-safety). Prefer a local model for sensitive work. If you choose a hosted API, use a separate key with usage limits. Switching providers or closing the dialog clears the key from the editor. [Inspect the request code](web/src/localApi.ts).

<a id="github-save"></a>

## Open and save files on GitHub

1. In the [hosted editor](https://losnah-think.github.io/mumu/?edit), click **GitHub → GitHub 로그인** (Sign in) and authorize the popup. Local builds support file downloads via **내보내기** (Export).
2. Follow **앱 설치 · 저장소 선택** (Install app and select repositories) to [MUMU Diagram](https://github.com/apps/mumu-diagram). Choose **Only select repositories**. The app needs read and write access to contents and read access to metadata. Return to the editor and click **저장소 새로고침** (Refresh repositories).
3. Choose a repository and a path such as `diagrams/checkout.flow`. **현재 페이지** (Current page) includes source and comments up to 256 KiB. **전체 프로젝트** (Whole project) saves all pages, original files and source lines in a `.flowproj` up to 1 MiB.
4. Click **GitHub에 저장** (Save to GitHub). Review visibility, default branch and path before confirming the commit. Public repositories expose both content and history. For an existing file, first use **열기** (Open) at the same path. If the remote version changes after you open it, the editor blocks the overwrite.

**MUMU does not autosave to GitHub or store documents or model API keys on its servers.** A [stateless login function](auth/api/exchange.mjs) in Seoul exchanges a one-time authorization code and PKCE verifier for an access token and passes it back to your browser without retaining it. Documents and model keys never enter that function. The browser [transfers files directly to and from GitHub](web/src/github.ts). The token lives only in tab memory. Click **연결 해제** (Disconnect) or reload to clear the session. [Manage installation permissions on GitHub](https://docs.github.com/en/apps/using-github-apps/reviewing-and-modifying-installed-github-apps).

## Agent skill

Install the [MUMU skill](skills/mumu/SKILL.md) for your agent from your project directory using Node.js.

**Codex**

```sh
npx skills add losnah-think/mumu --skill mumu --agent codex
```

**Claude Code**

```sh
npx skills add losnah-think/mumu --skill mumu --agent claude-code
```

Both agents use the same CLI to render and validate files. Install it once. For Windows or a Rust build, see [the steps above](#mcp).

```sh
curl -fsSL https://github.com/losnah-think/mumu/releases/latest/download/install.sh | sh
```

Start a new session. Prefix either request with **`$mumu` in Codex** or **`/mumu` in Claude Code**.

> Draw a purchase approval workflow. If approved, create an order. If rejected, explain the reason and let the requester revise and resubmit. Check that the loop has an exit. Save purchase.flow and purchase.svg.

For a follow-up to the video, unpack the [demo ZIP](https://github.com/losnah-think/mumu/releases/download/v0.1.0/MUMU-Branches-demo.zip) and try this in `demo/source`.

> Read rules.flow and checkout.flow. Draw a sequence diagram for a declined card. Release the reserved stock and notify the shopper before ending the interaction. Omit order creation and fulfillment. Save declined.flow and declined.svg, report the showcase audit results and keep the originals unchanged.

<a id="cli"></a>

## Replay the demo from the terminal

After installing the CLI, clone the repository and open the examples directory. If you already unpacked the ZIP, skip the clone and run the MUMU commands in `demo/source`.

```sh
git clone https://github.com/losnah-think/mumu.git
cd mumu/examples/commerce
```

```sh
mumu render atlas.flow -o atlas.svg
mumu render rules.flow -o rules.svg
mumu render checkout.flow -o checkout.svg
mumu render orders.flow -o orders.svg
mumu check rules.flow
mumu audit rules.flow showcase
mumu book atlas.flow rules.flow checkout.flow orders.flow -o system.drawio
mumu pages system.drawio
```

- The original `rules.flow` returns `[]` from `check`. The `showcase` audit reports 14 nodes, 13 edges, zero errors and zero warnings. For automation, check the exit status and require `"passed": true` in the [audit JSON](docs/quality.md).
- `mumu pages` lists four pages. Run `mumu from-drawio system.drawio 2 -o restored.flow` to recover the editable checkout rules from page two.
- For a single diagram, run `mumu drawio rules.flow -o rules.drawio`. Generate an offline viewer with `mumu viewer rules.flow -o rules.html`.
- `-o` creates a new file and refuses to overwrite an existing one.
- `mumu mcp [folder]` is the MCP server your agent starts. See [Draw the flow while the agent writes the code](#mcp).
- Mermaid and PlantUML support is partial. Keep originals when converting to draw.io because layouts and styles can change. Editable exports and standalone HTML can include source text and metadata. Review them before sharing.

## License

MUMU code and the skill use the [MIT license](LICENSE). Bundled icons retain their own terms, including [35 brand logos from Simple Icons (CC0 1.0, trademarks of their owners)](src/icons/LOGO-LICENSE), [Open Iconic (MIT)](src/standalone/assets/ICON-LICENSE) and [Open Security Architecture and its adaptations (CC BY-SA 4.0)](src/standalone/assets/OSA-LICENSE).
