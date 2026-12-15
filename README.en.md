<img align="right" width="80" src="web/public/mumu-icon.svg" alt="MUMU">

# MUMU

[Try the English example](https://losnah-think.github.io/mumu/?example=approval) · [Install the agent skill](#agent-skill) · [한국어](README.md)

Write a workflow one step per line. MUMU draws the diagram as you type. Rename a step on the canvas and the corresponding line changes in your source.

[![Rename Review budget on the canvas and watch line 3 update](docs/demo.gif)](https://losnah-think.github.io/mumu/?example=approval)

The editor runs a Rust engine in your browser through WebAssembly. You can open and edit diagrams without an account, an API key, or a local installation.

## Try a purchase approval

[Open the example](https://losnah-think.github.io/mumu/?example=approval) to see this text and its diagram side by side. The interface is in Korean, and diagram labels can be in English.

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

Use **내보내기** (Export) to save the editable `.flow` source or download an SVG. Save before closing the tab. The editor does not autosave.

**What happens after a rejection?** Compare [closing the request](https://losnah-think.github.io/mumu/?example=approval) with [revising and resubmitting it](https://losnah-think.github.io/mumu/?example=resubmit). In the second example, `goto request` sends the requester back to the start. MUMU flags the loop with `cycle` so you can check that it is intentional. Approval still leads to an exit.

## Agent skill

The [MUMU skill](skills/mumu/SKILL.md) helps a coding agent turn a description into editable source, check branches and exits, and export the result. Install the skill with Node.js and the companion CLI with Rust stable and Cargo.

```sh
npx skills add losnah-think/mumu --skill mumu --agent codex
cargo install --locked --git https://github.com/losnah-think/mumu --bin mumu
```

In a new Codex conversation, try this request.

> Use `$mumu` to draw a purchase approval workflow. If a request is rejected, send the reason back to the requester and let them resubmit. Check that the loop has an exit. Save the .flow source and an SVG.

## Check and export from the terminal

Save the example above as `purchase.flow`. The CLI uses the same engine as the browser.

```sh
mumu check purchase.flow
mumu audit purchase.flow showcase
mumu render purchase.flow -o purchase.svg
mumu drawio purchase.flow -o purchase.drawio
mumu viewer purchase.flow -o purchase.html
```

- `check` lists warnings. For automated checks, require both a successful exit and `"passed": true` in the audit JSON. The `showcase` profile flags errors and warnings.
- `-o` creates a new file and refuses to overwrite an existing one.
- MUMU supports [17 diagram types](docs/language.md). Mermaid and PlantUML support is partial. Keep the original when converting to draw.io because layouts and styles can change.
- Editable exports and standalone HTML can include source text and metadata. Review them before sharing.

## License

MUMU code and the skill use the [MIT license](LICENSE). Bundled icons retain their own terms, including [Open Iconic (MIT)](src/standalone/assets/ICON-LICENSE) and [Open Security Architecture and its adaptations (CC BY-SA 4.0)](src/standalone/assets/OSA-LICENSE).
