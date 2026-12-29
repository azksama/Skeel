import { executePreview, type PreviewLibrary } from "./preview";
import type { ExecuteRequest } from "../types";

// Le navigateur simule le store dans un worker jetable pour pouvoir interrompre
// un script synchrone. La version native utilise exclusivement Boa via Tauri.
self.onmessage = async ({ data }: MessageEvent<{ state: PreviewLibrary; request: ExecuteRequest }>) => {
  self.postMessage(await executePreview(data.state, data.request));
};
