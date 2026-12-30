import {defineConfig} from "vite"
import tailwindcss from "@tailwindcss/vite"

export default defineConfig({
  plugins:[tailwindcss()],
  build:{
    cssCodeSplit:false,
    rollupOptions:{output:{entryFileNames:"studio.js",assetFileNames:"studio.[ext]"}}
  }
})
