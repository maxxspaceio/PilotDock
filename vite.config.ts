import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
export default defineConfig({
  plugins: [react()], clearScreen: false,
  // logo 走 public/ 静态文件且禁止小图内联，避免 data URI 被 CSP 拦截破图
  build: { assetsInlineLimit: 0 },
  server: { port: 1421, strictPort: true, watch: { ignored: ["**/src-tauri/**"] } },
});
