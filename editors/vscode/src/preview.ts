import * as path from "node:path";
import * as vscode from "vscode";

export interface Drawing {
  uri: string;
  /** None while the source has a mistake. */
  svg: string | null;
}

interface Preview {
  uri: vscode.Uri;
  panel: vscode.WebviewPanel;
}

/** The panels that show a drawing beside its source, one for each source. */
export class Previews implements vscode.Disposable, vscode.WebviewPanelSerializer<{ uri: string }> {
  static readonly viewType = "trame.preview";

  private readonly previews = new Map<string, Preview>();

  constructor(
    private readonly extensionUri: vscode.Uri,
    private readonly ask: (uri: vscode.Uri, open: boolean) => void,
  ) {}

  get active(): vscode.Uri | undefined {
    return [...this.previews.values()].find(({ panel }) => panel.active)?.uri;
  }

  open(uri: vscode.Uri): void {
    const known = this.previews.get(uri.toString());
    if (known) {
      known.panel.reveal(undefined, true);
      return;
    }
    const panel = vscode.window.createWebviewPanel(
      Previews.viewType,
      "",
      { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true },
      {},
    );
    this.fill(uri, panel);
  }

  /** Brings back the panel of the last session. */
  async deserializeWebviewPanel(panel: vscode.WebviewPanel, state?: { uri: string }): Promise<void> {
    if (!state) {
      panel.dispose();
      return;
    }
    const uri = vscode.Uri.parse(state.uri);
    this.fill(uri, panel);
    // The language server only draws the documents that are open.
    await vscode.workspace.openTextDocument(uri).then(undefined, () => panel.dispose());
  }

  show({ uri, svg }: Drawing): void {
    // Both sides may escape an address in their own way.
    const preview = this.previews.get(vscode.Uri.parse(uri).toString());
    void preview?.panel.webview.postMessage({ svg });
  }

  /** Asks again for the drawings, all of them or the one of a source. */
  resume(uri?: vscode.Uri): void {
    for (const preview of this.previews.values()) {
      if (!uri || preview.uri.toString() === uri.toString()) {
        this.ask(preview.uri, true);
      }
    }
  }

  dispose(): void {
    for (const { panel } of [...this.previews.values()]) {
      panel.dispose();
    }
  }

  private fill(uri: vscode.Uri, panel: vscode.WebviewPanel): void {
    const key = uri.toString();
    const media = vscode.Uri.joinPath(this.extensionUri, "media");
    panel.title = `Preview ${path.basename(uri.path)}`;
    panel.iconPath = vscode.Uri.joinPath(this.extensionUri, "file.svg");
    panel.webview.options = { enableScripts: true, localResourceRoots: [media] };
    this.previews.set(key, { uri, panel });
    // The page asks for its drawing each time it loads, also when it was hidden.
    panel.webview.onDidReceiveMessage(() => this.ask(uri, true));
    panel.onDidDispose(() => {
      this.previews.delete(key);
      this.ask(uri, false);
    });
    panel.webview.html = page(panel.webview, media, key);
  }
}

function page(webview: vscode.Webview, media: vscode.Uri, uri: string): string {
  const file = (name: string) => webview.asWebviewUri(vscode.Uri.joinPath(media, name)).toString();
  const attribute = uri.replaceAll("&", "&amp;").replaceAll('"', "&quot;");
  // The drawing is shown as an image: nothing in it can run.
  const policy = `default-src 'none'; img-src blob:; style-src ${webview.cspSource}; script-src ${webview.cspSource}`;
  return `<!DOCTYPE html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta http-equiv="Content-Security-Policy" content="${policy}" />
    <link rel="stylesheet" href="${file("preview.css")}" />
  </head>
  <body data-uri="${attribute}">
    <main id="view" tabindex="0" aria-label="Diagram"><img id="drawing" alt="" draggable="false" hidden /></main>
    <p id="state" role="status">Composing the diagram</p>
    <div id="zoom" role="toolbar" aria-label="Zoom">
      <button id="out" title="Zoom out">−</button>
      <button id="level" title="Actual size">100%</button>
      <button id="in" title="Zoom in">+</button>
      <button id="fit" title="Fit in the panel">Fit</button>
    </div>
    <script src="${file("preview.js")}"></script>
  </body>
</html>`;
}
