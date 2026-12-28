import { feature } from "topojson-client";
import type { GeometryCollection, Topology } from "topojson-specification";
import world from "world-atlas/countries-50m.json?url";

type World = Topology<{ countries: GeometryCollection }>;

/** Longitude and latitude. */
type Point = number[];

let known: Promise<Point[][]> | undefined;

/** The edge of every piece of land. It comes from Raff, so nobody learns which place is looked at. */
async function load(): Promise<Point[][]> {
  const answer = await fetch(world);
  if (!answer.ok) throw new Error();
  const all: World = await answer.json();
  return feature(all, all.objects.countries).features.flatMap(({ geometry }) => {
    if (geometry.type === "Polygon") return geometry.coordinates;
    return geometry.type === "MultiPolygon" ? geometry.coordinates.flat() : [];
  });
}

/**
 * The land around a place, as the path of an SVG. The place is at 0, 0, north is up, and one unit is
 * one degree of latitude.
 */
export async function around(latitude: number, longitude: number, far: number): Promise<string> {
  known ??= load();
  known.catch(() => (known = undefined)); // the next one tries again
  const edges = await known;
  // The way around the world is shorter up there.
  const narrow = Math.max(0.1, Math.cos((latitude * Math.PI) / 180));
  const parts: string[] = [];
  for (const edge of edges) {
    // The map ends at 180 degrees, and the world does not.
    for (const turn of [-360, 0, 360]) {
      const points = edge.map(
        ([x, y]) => [(x! + turn - longitude) * narrow, latitude - y!] as const,
      );
      const isNear =
        points.some(([x]) => x > -far) &&
        points.some(([x]) => x < far) &&
        points.some(([, y]) => y > -far) &&
        points.some(([, y]) => y < far);
      if (isNear) parts.push(points.map(([x, y]) => `${x.toFixed(3)} ${y.toFixed(3)}`).join("L"));
    }
  }
  return parts.map((part) => `M${part}Z`).join("");
}
