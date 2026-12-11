package io.github.chatcarbo.cristogo

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import io.github.chatcarbo.cristogo.ui.CristoGoTheme
import io.github.chatcarbo.cristogo.ui.PlannerScreen

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            CristoGoTheme {
                PlannerScreen()
            }
        }
    }
}
