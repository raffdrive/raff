import { client } from "#lib/client.ts";
import { allNews } from "#lib/news.ts";

export async function load({ parent }) {
  await parent(); // Only for somebody who may be here.
  void client.prefetchInfiniteQuery(allNews);
}
