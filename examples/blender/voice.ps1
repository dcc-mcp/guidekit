param([ValidateSet("Test","Negative","Listen")][string]$Mode="Test", [string]$ReadyPath)
$ErrorActionPreference="Stop"
Add-Type -AssemblyName System.Speech
$culture=[Globalization.CultureInfo]::GetCultureInfo("zh-CN")
$engine=[System.Speech.Recognition.SpeechRecognitionEngine]::new($culture)
$phrase="你来帮我做"
try {
    $choices=[System.Speech.Recognition.Choices]::new([string[]]@($phrase,"不要帮我做","我自己做","取消","停止","下一步","你来帮我做完","你来帮我说"))
    $builder=[System.Speech.Recognition.GrammarBuilder]::new()
    $builder.Culture=$culture
    $builder.Append($choices)
    $engine.LoadGrammar([System.Speech.Recognition.Grammar]::new($builder))
    if ($Mode -eq "Listen") {
        $engine.SetInputToDefaultAudioDevice()
    } else {
        $stream=[IO.MemoryStream]::new()
        $voice=[System.Speech.Synthesis.SpeechSynthesizer]::new()
        $voice.SelectVoiceByHints([System.Speech.Synthesis.VoiceGender]::NotSet,[System.Speech.Synthesis.VoiceAge]::NotSet,0,$culture)
        $voice.SetOutputToWaveStream($stream)
        $voice.Speak($(if ($Mode -eq "Test") {$phrase} else {"不要帮我做"}))
        $voice.SetOutputToNull()
        $stream.Position=0
        $engine.SetInputToWaveStream($stream)
    }
    if ($ReadyPath) { [IO.File]::WriteAllText($ReadyPath,"ready") }
    $engine.BabbleTimeout=[TimeSpan]::FromSeconds(3)
    Write-Output "READY"
    $result=$engine.Recognize([TimeSpan]::FromSeconds(5))
    if ($result -and ($result.Text -replace "\s","") -ceq $phrase -and $result.Confidence -ge 0.8) {
        Write-Output "HELP"
    } else { Write-Output "REJECT" }
    if ($Mode -ne "Listen") { Write-Output "confidence=$($result.Confidence)" }
} finally {
    $engine.Dispose()
    if ($voice) { $voice.Dispose() }
    if ($stream) { $stream.Dispose() }
}
