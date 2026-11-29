import { defineConfig } from 'vite'

export default defineConfig({
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    // Le moteur Rust compile dans src-tauri/target : ne pas le surveiller (fichiers verrouillés sous Windows)
    watch: { ignored: ['**/src-tauri/**'] },
  },
  build: {
    target: 'es2022',
    minify: 'esbuild',
    sourcemap: false,
  },
})
