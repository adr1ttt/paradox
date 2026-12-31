import { defineConfig, type Plugin } from "vite";

/** Puts the script and the stylesheet inside index.html, so the page is one file. */
function inlineEverything(): Plugin {
  return {
    name: "inline-everything",
    enforce: "post",
    generateBundle(_options, bundle) {
      const page = bundle["index.html"];
      if (page?.type !== "asset") throw new Error("index.html is missing from the bundle");
      let html = String(page.source);
      let body = "";
      for (const [name, file] of Object.entries(bundle)) {
        if (file === page) continue;
        if (file.type === "chunk") {
          html = html.replace(/<script type="module"[^>]*><\/script>/, "");
          const code = file.code.replaceAll("</script", "<\\/script");
          body += `<script type="module">${code}</script>\n`;
        } else if (name.endsWith(".css")) {
          html = html.replace(/<link rel="stylesheet"[^>]*>/, () => `<style>${file.source}</style>`);
        } else {
          throw new Error(`${name} was not inlined`);
        }
        delete bundle[name];
      }
      page.source = html.replace("</body>", () => `${body}</body>`);
    },
  };
}

export default defineConfig(({ mode }) => {
  const single = mode === "single";
  return {
    base: "./",
    plugins: single ? [inlineEverything()] : [],
    build: {
      target: "es2023",
      outDir: single ? "dist-single" : "dist",
      assetsInlineLimit: single ? Number.MAX_SAFE_INTEGER : 0,
      modulePreload: false,
    },
  };
});
