package app.raffdrive.files

import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import app.raffdrive.login.Who

@Composable
fun Home(who: Who.Somebody) {
    Text(who.account.name)
}
