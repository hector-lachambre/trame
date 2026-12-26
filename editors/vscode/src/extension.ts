import { execFile } from "node:child_process";
import { existsSync } from "node:fs";
import { promisify } from "node:util";
import * as vscode from "vscode";
import { LanguageClient, State } from "vscode-languageclient/node";
import { type Drawing, Previews } from "./preview";

const run = promisify(execFile);

let client: LanguageClient | undefined;

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  const previews = new Previews(context.extensionUri, (uri, open) => {
    if (client?.state === State.Running) {
      void client.sendNotification("d6s/preview", { uri: uri.toString(), open });
    }
  });

  const start = async (): Promise<void> => {
    await client?.dispose();
    client = createClient(context);
    client.onNotification("d6s/drawing", (drawing: Drawing) => previews.show(drawing));
    try {
      await client.start();
      previews.resume();
    } catch (error) {
      void vscode.window.showErrorMessage(`d6s did not start: ${message(error)}`);
    }
  };

  const build = async (document: vscode.TextDocument, ...options: string[]): Promise<void> => {
    if (document.uri.scheme !== "file") {
      void vscode.window.showWarningMessage("Save the source first: the drawing is written next to it.");
      return;
    }
    try {
      await run(command(context), ["build", ...options, document.uri.fsPath]);
      vscode.window.setStatusBarMessage("$(check) Diagram built", 3000);
    } catch (error) {
      void vscode.window.showErrorMessage(`The diagram was not built. ${message(error)}`);
    }
  };

  const buildActive = async (...options: string[]): Promise<void> => {
    const document = source(previews);
    if (document && (!document.isDirty || (await document.save()))) {
      await build(document, ...options);
    }
  };

  context.subscriptions.push(
    previews,
    vscode.window.registerWebviewPanelSerializer(Previews.viewType, previews),
    vscode.commands.registerCommand("d6s.preview", () => {
      const document = source(previews);
      if (document) {
        previews.open(document.uri);
      }
    }),
    vscode.commands.registerCommand("d6s.build", () => buildActive()),
    vscode.commands.registerCommand("d6s.buildPng", () => buildActive("--png")),
    vscode.commands.registerCommand("d6s.recompose", () => buildActive("--recompose")),
    vscode.commands.registerCommand("d6s.restart", start),
    vscode.workspace.onDidOpenTextDocument((document) => previews.resume(document.uri)),
    vscode.workspace.onDidSaveTextDocument((document) => {
      const wanted = vscode.workspace.getConfiguration("d6s", document).get<string>("buildOnSave");
      if (document.languageId === "d6s" && wanted !== "off") {
        void build(document, ...(wanted === "svg and png" ? ["--png"] : []));
      }
    }),
    vscode.workspace.onDidChangeConfiguration((change) => {
      if (change.affectsConfiguration("d6s.path")) {
        void start();
      }
    }),
    vscode.workspace.onDidGrantWorkspaceTrust(start),
  );
  await start();
}

export async function deactivate(): Promise<void> {
  await client?.dispose();
}

function createClient(context: vscode.ExtensionContext): LanguageClient {
  return new LanguageClient(
    "d6s",
    { command: command(context), args: ["lsp"] },
    {
      documentSelector: [{ language: "d6s" }],
      // A lock or a theme that changes on the disk changes the drawing.
      synchronize: { fileEvents: vscode.workspace.createFileSystemWatcher("**/*.{d6s.lock,trame.lock,toml}") },
    },
  );
}

/** The command of the settings, else the one of the extension, else the one of the system. */
function command(context: vscode.ExtensionContext): string {
  const path = vscode.workspace.getConfiguration("d6s").get<string>("path");
  if (path) {
    return path;
  }
  const name = process.platform === "win32" ? "d6s.exe" : "d6s";
  const bundled = vscode.Uri.joinPath(context.extensionUri, "server", name).fsPath;
  return existsSync(bundled) ? bundled : name;
}

/** The source being edited, or the one whose preview has the focus. */
function source(previews: Previews): vscode.TextDocument | undefined {
  const active = vscode.window.activeTextEditor?.document;
  if (active?.languageId === "d6s") {
    return active;
  }
  const previewed = previews.active?.toString();
  return vscode.workspace.textDocuments.find((document) => document.uri.toString() === previewed);
}

function message(error: unknown): string {
  const { stderr } = error as { stderr?: string };
  return stderr?.trim() || (error instanceof Error ? error.message : String(error));
}
