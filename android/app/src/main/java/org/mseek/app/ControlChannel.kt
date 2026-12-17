package org.mseek.app

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.net.VpnService
import android.os.*
import android.system.Os
import android.system.OsConstants.*
import android.system.StructTimeval
import mseek.control.v1.Control.Request
import java.io.*
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicLong

internal const val CONTROL = "org.mseek.app.CONTROL"
internal const val SETTINGS = 2
internal const val STATUS = 3
internal const val VERSION = 1
private val ids = AtomicLong()
internal fun command(): Request.Builder = Request.newBuilder().setProtocolVersion(VERSION).setId(ids.incrementAndGet())

internal fun DataInputStream.frame(limit: Int): ByteArray {
    val size = readInt()
    require(size in 0..limit)
    return ByteArray(size).also { readFully(it) }
}

internal fun DataOutputStream.frame(bytes: ByteArray) {
    writeInt(bytes.size)
    write(bytes)
}

internal fun <Result> ParcelFileDescriptor.transfer(deadline: Long, block: (DataInputStream, DataOutputStream) -> Result) = use {
    val remaining = deadline - SystemClock.elapsedRealtime()
    if (remaining <= 0) throw java.net.SocketTimeoutException()
    val timeout = StructTimeval.fromMillis(remaining)
    Os.setsockoptTimeval(fileDescriptor, SOL_SOCKET, SO_RCVTIMEO, timeout)
    Os.setsockoptTimeval(fileDescriptor, SOL_SOCKET, SO_SNDTIMEO, timeout)
    val input = DataInputStream(FileInputStream(fileDescriptor))
    val output = DataOutputStream(FileOutputStream(fileDescriptor))
    block(input, output)
}

internal class ControlChannel(private val context: Context) : ServiceConnection {
    private val main = Handler(Looper.getMainLooper())
    private var service: Messenger? = null
    private val pending = ArrayDeque<Message>()
    private var bound = false

    private fun send(message: Message) {
        val remote = service
        if (remote != null) {
            try { remote.send(message) } catch (_: RemoteException) {
                service = null
            } finally { message.data.getParcelable<ParcelFileDescriptor>(CONTROL)?.close() }
        } else {
            if (!bound) {
                val intent = Intent(context, TunnelService::class.java).setAction(CONTROL)
                bound = context.bindService(intent, this, Context.BIND_AUTO_CREATE)
            }
            if (bound) pending.addLast(message) else message.data.getParcelable<ParcelFileDescriptor>(CONTROL)?.close()
        }
    }

    override fun onServiceConnected(name: ComponentName, binder: IBinder) {
        service = Messenger(binder)
        while (pending.isNotEmpty()) send(pending.removeFirst())
    }

    override fun onServiceDisconnected(name: ComponentName) { service = null }
    override fun onBindingDied(name: ComponentName) {
        context.unbindService(this)
        bound = false
        service = null
        val queued = pending.toList()
        pending.clear()
        queued.forEach(::send)
    }

    fun settings(options: Bundle) = send(Message.obtain().apply { what = SETTINGS; data = options })
    fun report(status: Bundle) = send(Message.obtain().apply { what = STATUS; data = status })

    fun exchange(operation: String, bytes: ByteArray, deadline: Long): ByteArray? {
        val (local, remote) = ParcelFileDescriptor.createSocketPair()
        val message = Message.obtain().apply {
            what = 1
            data = Bundle().apply {
                putParcelable(CONTROL, remote)
                putString("operation", operation)
                putLong("deadline", deadline)
            }
        }
        main.post { if (SystemClock.elapsedRealtime() < deadline) send(message) else remote.close() }
        return try {
            local.transfer(deadline) { input, output ->
                output.frame(bytes)
                input.frame(8 shl 20).takeIf { it.isNotEmpty() }
            }
        } finally {
            main.post { if (pending.remove(message)) remote.close() }
        }
    }
}

internal object Business {
    init { System.loadLibrary("nsh") }
    private val main = Handler(Looper.getMainLooper())
    private lateinit var context: Context
    lateinit var channel: ControlChannel
        private set
    private lateinit var vault: Vault
    var activity: MainActivity? = null
    private var permission: CompletableFuture<Boolean>? = null
    private external fun start(directory: String, languages: String)
    external fun setForeground(visible: Boolean)
    external fun setConnected(connect: Boolean)

    fun open(owner: Context) {
        if (!::context.isInitialized) {
            context = owner.applicationContext
            channel = ControlChannel(context)
            vault = Vault(context)
        }
        start(context.filesDir.path, android.os.LocaleList.getDefault().toLanguageTags())
    }

    fun credential(operation: String, key: String, value: String) = vault.access(operation, key, value)

    fun permissionResult(granted: Boolean) {
        permission?.complete(granted)
        permission = null
    }

    fun exchange(operation: String, bytes: ByteArray, timeout: Int): ByteArray? {
        val deadline = SystemClock.elapsedRealtime() + timeout
        return try {
            if (operation == "prepare" && VpnService.prepare(context) != null) {
                val result = CompletableFuture<Boolean>()
                main.post {
                    val owner = activity
                    if (owner == null || permission != null || SystemClock.elapsedRealtime() >= deadline) result.complete(false)
                    else {
                        permission = result
                        try { owner.requestPermission() } catch (_: RuntimeException) { permissionResult(false) }
                    }
                }
                try {
                    if (!result.get(timeout.toLong(), TimeUnit.MILLISECONDS)) return byteArrayOf(0)
                } finally {
                    main.post { if (permission === result) permission = null }
                }
            }
            channel.exchange(operation, bytes, deadline)
        } catch (_: java.util.concurrent.TimeoutException) {
            byteArrayOf()
        } catch (_: IOException) {
            if (SystemClock.elapsedRealtime() >= deadline) byteArrayOf() else null
        }
    }
}
