package app.raffdrive.view

import org.junit.Assert.assertEquals
import org.junit.Test

class CropTest {
    private fun same(one: Crop, other: Crop) {
        for (edge in listOf(Crop::left, Crop::top, Crop::right, Crop::bottom)) {
            assertEquals(edge(one), edge(other), 0.0001f)
        }
    }

    private val part = Crop(0.1f, 0.2f, 0.5f, 0.9f)

    @Test fun cornersAndEdgesStayInside() {
        same(Crop(0.2f, 0.3f, 0.5f, 0.9f), part.pull(Handle.TopLeft, 0.1f, 0.1f))
        same(Crop(0f, 0f, 0.5f, 0.9f), part.pull(Handle.TopLeft, -9f, -9f))
        same(Crop(0.1f, 0.2f, 1f, 0.9f), part.pull(Handle.Right, 9f, 9f))
        same(Crop(0.46f, 0.2f, 0.5f, 0.9f), part.pull(Handle.Left, 9f, 0f))
    }

    @Test fun allOfItMovesAndKeepsItsSize() {
        same(Crop(0.6f, 0f, 1f, 0.7f), part.pull(Handle.All, 9f, -9f))
    }

    @Test fun fourQuartersAreNothingAndSoAreTwoMirrors() {
        same(part, part.turned().turned().turned().turned())
        same(part, part.mirrored().mirrored())
        same(Crop(0.1f, 0.1f, 0.8f, 0.5f), part.turned())
    }
}
