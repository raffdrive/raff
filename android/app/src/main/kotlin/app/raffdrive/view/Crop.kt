package app.raffdrive.view

/** What stays of a picture: the places of its four edges, from 0 to 1. The same as `crop.ts` on the website. */
data class Crop(val left: Float = 0f, val top: Float = 0f, val right: Float = 1f, val bottom: Float = 1f) {
    val width get() = right - left
    val height get() = bottom - top
    val isAll get() = this == Crop()

    /** A handle moves so far. It never leaves the picture, and the edges never pass each other. */
    fun pull(handle: Handle, x: Float, y: Float): Crop {
        if (handle == Handle.All) {
            val across = x.coerceIn(-left, 1 - right)
            val down = y.coerceIn(-top, 1 - bottom)
            return Crop(left + across, top + down, right + across, bottom + down)
        }
        return Crop(
            if (handle.across < 0) (left + x).coerceIn(0f, right - LEAST) else left,
            if (handle.down < 0) (top + y).coerceIn(0f, bottom - LEAST) else top,
            if (handle.across > 0) (right + x).coerceIn(left + LEAST, 1f) else right,
            if (handle.down > 0) (bottom + y).coerceIn(top + LEAST, 1f) else bottom
        )
    }

    /** The same part, after the picture was turned a quarter to the right. */
    fun turned() = Crop(1 - bottom, left, 1 - top, right)

    /** The same part, after left and right changed places. */
    fun mirrored() = Crop(1 - right, top, 1 - left, bottom)

    private companion object {
        /** Smaller than this, nobody can hold it any more. */
        const val LEAST = 0.04f
    }
}

/** What a finger holds: a corner, an edge, or all of it. */
enum class Handle(val across: Int, val down: Int) {
    TopLeft(-1, -1),
    TopRight(1, -1),
    BottomLeft(-1, 1),
    BottomRight(1, 1),
    Left(-1, 0),
    Right(1, 0),
    Top(0, -1),
    Bottom(0, 1),
    All(0, 0)
}
