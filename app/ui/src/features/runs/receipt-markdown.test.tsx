import { describe, expect, it } from "vitest";
import { receiptParts } from "./receipt-markdown";

describe("receipt parts", () => {
  it("draws an image line where the receipt names it and keeps the text around it", () => {
    const markdown = "# 1. Add orders.\n\n## Database changes\n\n![Database changes](./01-add-orders-aa11/database.svg)\n\n- ＋ index on orders.customer_id\n<!-- id: aa11 -->";
    expect(receiptParts(markdown)).toEqual([
      { kind: "text", text: "# 1. Add orders.\n\n## Database changes" },
      { kind: "image", alt: "Database changes", path: "01-add-orders-aa11/database.svg" },
      { kind: "text", text: "- ＋ index on orders.customer_id" },
    ]);
  });

  it("leaves an image outside the receipts folder as text", () => {
    expect(receiptParts("![x](https://example.com/a.png)")).toEqual([{ kind: "text", text: "![x](https://example.com/a.png)" }]);
  });
});
