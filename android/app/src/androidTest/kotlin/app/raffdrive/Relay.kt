package app.raffdrive

import java.io.IOException
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.util.concurrent.CopyOnWriteArraySet
import kotlin.concurrent.thread

/** Stands between the app and a server, so a test can take the connection away. */
class Relay(private val host: String, private val port: Int) {
    private val door = ServerSocket(0, 50, InetAddress.getByName("127.0.0.1"))
    private val open = CopyOnWriteArraySet<Socket>()
    val address = "http://127.0.0.1:${door.localPort}"

    @Volatile var isLost = false
        set(value) {
            field = value
            if (value) open.forEach { it.close() }
        }

    init {
        thread(isDaemon = true) {
            while (true) {
                val app = door.accept()
                if (isLost) app.close() else thread(isDaemon = true) { join(app) }
            }
        }
    }

    private fun join(app: Socket) = try {
        val server = Socket(host, port)
        open += listOf(app, server)
        thread(isDaemon = true) { pass(server, app) }
        pass(app, server)
    } catch (_: IOException) {
        app.close()
    }

    private fun pass(from: Socket, to: Socket) {
        try {
            from.getInputStream().copyTo(to.getOutputStream())
        } catch (_: IOException) {
            // One of them hung up.
        } finally {
            for (it in listOf(from, to)) {
                it.close()
                open -= it
            }
        }
    }
}
