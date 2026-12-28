import { expect, test } from "vitest";
import { plainText } from "./markdown";

test("limpa a marcação das notas de versão", () => {
  const text = plainText(
    "## Fixes\r\n- **Fixed** a [crash](https://x.y/z) in `Foo`\n  * nested\n\n\n\n![img](a.png)<br><b>End</b>\n---\n2 * 3 * 4",
  );
  expect(text).toBe("Fixes\n• Fixed a crash in Foo\n  • nested\n\nEnd\n\n2 * 3 * 4");
});
