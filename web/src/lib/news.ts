import { getMyNewsQueryKey, myNews } from "#lib/api/index.ts";

/** What I should know, in parts. */
export const allNews = {
  queryKey: [...getMyNewsQueryKey(), "all"],
  queryFn: ({ pageParam: after, signal }: { pageParam?: string; signal: AbortSignal }) =>
    myNews({ after, most: 50 }, { signal }),
  initialPageParam: undefined as string | undefined,
  getNextPageParam: ({ next }: { next?: string | null }) => next ?? undefined,
};
