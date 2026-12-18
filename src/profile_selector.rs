// Copyright (c) 2025 Yoshiori Shoji
//
// This software is released under the MIT License.
// https://opensource.org/licenses/MIT

use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::Path;
use url::Url;

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Browser {
    #[default]
    #[serde(alias = "chrome")]
    Chromium,
    Firefox,
}

#[derive(Deserialize, Debug, Clone)]
pub struct ProfileMapping {
    pub name: String,
    pub profile_directory: String,
    pub url_patterns: Vec<String>,
    pub chrome_path: Option<String>,
    #[serde(default)]
    pub browser: Browser,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchCommand {
    pub program: String,
    pub args: Vec<String>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Config {
    pub default_profile: Option<String>,
    #[serde(default)]
    pub profiles: Vec<ProfileMapping>,
    pub chrome_path: Option<String>,
}

pub fn parse_config(config_str: &str) -> Result<Config> {
    let config: Config = toml::from_str(config_str).with_context(|| "Failed to parse TOML config string")?;
    validate_config(&config)?;
    Ok(config)
}

fn find_profile_by_name<'a>(profiles: &'a [ProfileMapping], name: &str) -> Option<&'a ProfileMapping> {
    profiles.iter().find(|p| p.name == name)
}

pub fn validate_config(config: &Config) -> Result<()> {
    // Check if default_profile exists in profiles
    if let Some(default_name) = &config.default_profile {
        if let Some(profile) = find_profile_by_name(&config.profiles, default_name) {
            // Warn if default profile has URL patterns (should be empty for fallback)
            if !profile.url_patterns.is_empty() {
                eprintln!("Warning: Default profile '{}' has URL patterns. Default profiles should have empty url_patterns as they serve as fallback for unmatched URLs.", default_name);
            }
        } else {
            return Err(anyhow::anyhow!("Default profile '{}' not found in profiles configuration", default_name));
        }
    }
    Ok(())
}

pub fn find_matching_profile(config: &Config, url_str: &str) -> Result<Option<ProfileMapping>> {
    let parsed_url =
        Url::parse(url_str).with_context(|| format!("Failed to parse URL: {}", url_str))?;
    let host = parsed_url.host_str().unwrap_or_default();

    let mut selected_profile: Option<ProfileMapping> = None;
    let mut longest_match_len = 0;

    for mapping in &config.profiles {
        for pattern in &mapping.url_patterns {
            if (host.contains(pattern) || url_str.contains(pattern)) && pattern.len() > longest_match_len {
                selected_profile = Some(mapping.clone());
                longest_match_len = pattern.len();
                println!(
                    "Matched profile: {} (directory: {}) with pattern '{}' (len: {}) for URL: {}",
                    mapping.name,
                    mapping.profile_directory,
                    pattern,
                    pattern.len(),
                    url_str
                );
                // We don't break here anymore, we want to find the longest match among all patterns
            }
        }
    }

    Ok(selected_profile)
}


const FALLBACK_PROFILE_DIRECTORY: &str = "Default";
const FIREFOX_DEFAULT_EXECUTABLE: &str = "firefox";

/// Returns the matched profile, else the default profile, else None.
fn select_profile(config: &Config, url: &str) -> Result<Option<ProfileMapping>> {
    if let Some(profile) = find_matching_profile(config, url)? {
        return Ok(Some(profile));
    }
    let Some(default_name) = &config.default_profile else {
        return Ok(None);
    };
    let default_profile = find_profile_by_name(&config.profiles, default_name).ok_or_else(|| {
        anyhow::anyhow!(
            "Default profile '{}' not found, but was specified in config. This should have been caught by validation.",
            default_name
        )
    })?;
    Ok(Some(default_profile.clone()))
}

pub fn resolve_launch_command(config: &Config, url: &str) -> Result<LaunchCommand> {
    let Some(profile) = select_profile(config, url)? else {
        return Ok(LaunchCommand {
            program: determine_chrome_executable_with_profile(config, None),
            args: vec![
                format!("--profile-directory={}", FALLBACK_PROFILE_DIRECTORY),
                url.to_string(),
            ],
        });
    };

    match profile.browser {
        Browser::Chromium => Ok(LaunchCommand {
            program: determine_chrome_executable_with_profile(config, Some(&profile)),
            args: vec![
                format!("--profile-directory={}", profile.profile_directory),
                url.to_string(),
            ],
        }),
        // The global chrome_path points at a Chromium browser, so Firefox
        // profiles only honor their own path.
        Browser::Firefox => Ok(LaunchCommand {
            program: profile
                .chrome_path
                .clone()
                .unwrap_or_else(|| FIREFOX_DEFAULT_EXECUTABLE.to_string()),
            args: vec!["-P".to_string(), profile.profile_directory.clone(), url.to_string()],
        }),
    }
}

pub fn determine_chrome_executable_with_profile(config: &Config, profile: Option<&ProfileMapping>) -> String {
    // First check if the profile has a specific Chrome path
    if let Some(prof) = profile {
        if let Some(chrome_path) = &prof.chrome_path {
            return chrome_path.clone();
        }
    }
    
    // Fall back to global config chrome_path
    config.chrome_path.clone().unwrap_or_else(|| {
        // Common paths for Chrome/Chromium on Linux
        if Path::new("/usr/bin/google-chrome-stable").exists() {
            "/usr/bin/google-chrome-stable".to_string()
        } else if Path::new("/usr/bin/google-chrome").exists() {
            "/usr/bin/google-chrome".to_string()
        } else if Path::new("/usr/bin/google-chrome-beta").exists() {
            "/usr/bin/google-chrome-beta".to_string()
        } else if Path::new("/usr/bin/chromium-browser").exists() {
            "/usr/bin/chromium-browser".to_string()
        } else if Path::new("/usr/bin/chromium").exists() {
            "/usr/bin/chromium".to_string()
        }
        // macOS specific path
        else if Path::new("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome").exists() {
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".to_string()
        } else if Path::new("/Applications/Google Chrome Beta.app/Contents/MacOS/Google Chrome Beta").exists() {
            "/Applications/Google Chrome Beta.app/Contents/MacOS/Google Chrome Beta".to_string()
        }
        // Add Windows paths if necessary, though direct execution might differ.
        // else if Path::new("C:\Program Files\Google\Chrome\Application\chrome.exe").exists() {
        //     "C:\Program Files\Google\Chrome\Application\chrome.exe".to_string()
        // }
        // else if Path::new("C:\Program Files (x86)\Google\Chrome\Application\chrome.exe").exists() {
        //     "C:\Program Files (x86)\Google\Chrome\Application\chrome.exe".to_string()
        // }
        else {
            // Fallback, user might need to specify in config.toml or ensure it's in PATH
            "google-chrome".to_string()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_config() -> Config {
        Config {
            default_profile: Some("DefaultProfile".to_string()),
            profiles: vec![
                ProfileMapping {
                    name: "Work".to_string(),
                    profile_directory: "Profile 1".to_string(),
                    url_patterns: vec!["github.com".to_string(), "work.example.com".to_string()],
                    chrome_path: None,
                    browser: Browser::Chromium,
                },
                ProfileMapping {
                    name: "Personal".to_string(),
                    profile_directory: "Profile 2".to_string(),
                    url_patterns: vec!["youtube.com".to_string(), "personal.blog".to_string()],
                    chrome_path: None,
                    browser: Browser::Chromium,
                },
                ProfileMapping {
                    name: "Shopping".to_string(),
                    profile_directory: "Profile 3".to_string(),
                    url_patterns: vec!["amazon.com".to_string()],
                    chrome_path: None,
                    browser: Browser::Chromium,
                },
            ],
            chrome_path: None, // Test default path detection or provide one
        }
    }

    #[test]
    fn test_parse_valid_config() {
        let config_content = r#"
            default_profile = "Default"
            chrome_path = "/usr/bin/custom-chrome"

            [[profiles]]
            name = "Work"
            profile_directory = "WorkProfile"
            url_patterns = ["work.com", "project.site"]

            [[profiles]]
            name = "Personal"
            profile_directory = "PersonalProfile"
            url_patterns = ["personal.com"]

            [[profiles]]
            name = "Default"
            profile_directory = "DefaultProfile"
            url_patterns = []
        "#;
        let config = parse_config(config_content).unwrap();
        assert_eq!(config.default_profile, Some("Default".to_string()));
        assert_eq!(config.chrome_path, Some("/usr/bin/custom-chrome".to_string()));
        assert_eq!(config.profiles.len(), 3);
        assert_eq!(config.profiles[0].name, "Work");
        assert_eq!(config.profiles[0].profile_directory, "WorkProfile");
    }

    #[test]
    fn test_parse_invalid_config() {
        let config_content = "this is not toml";
        assert!(parse_config(config_content).is_err());
    }

    #[test]
    fn test_find_profile_work() {
        let config = create_test_config();
        let profile = find_matching_profile(&config, "https://github.com/user/repo").unwrap();
        assert!(profile.is_some());
        assert_eq!(profile.unwrap().profile_directory, "Profile 1");

        let profile_direct_match = find_matching_profile(&config, "https://work.example.com/dashboard").unwrap();
        assert!(profile_direct_match.is_some());
        assert_eq!(profile_direct_match.unwrap().profile_directory, "Profile 1");
    }

    #[test]
    fn test_find_profile_personal() {
        let config = create_test_config();
        let profile = find_matching_profile(&config, "https://www.youtube.com/watch?v=video").unwrap();
        assert!(profile.is_some());
        assert_eq!(profile.unwrap().profile_directory, "Profile 2");
    }

    #[test]
    fn test_find_profile_shopping_direct_url_match() {
        // Test a case where the pattern might be a full URL or a very specific path part
        let mut test_config_specific_url = create_test_config();
        // Ensure the more specific pattern is added.
        // For the test to be robust, the order in `profiles` shouldn't strictly matter if logic is correct.
        // However, to ensure this specific mapping is tested against others, we can add it.
        test_config_specific_url.profiles.insert(0, ProfileMapping { // Insert at the beginning to test against general later
            name: "SpecificDeal".to_string(),
            profile_directory: "DealProfile".to_string(),
            url_patterns: vec!["amazon.com/deals/today".to_string()],
            chrome_path: None,
            browser: Browser::Chromium,
        });

        let profile = find_matching_profile(&test_config_specific_url, "https://www.amazon.com/deals/today?ref=nav").unwrap();
        assert!(profile.is_some());
        assert_eq!(profile.unwrap().profile_directory, "DealProfile");

        // Check that a more general amazon.com still matches "Profile 3" from the original create_test_config()
        // if "SpecificDeal" was not present or did not match.
        let general_amazon_config = create_test_config(); // Use original config for this part of the test
        let general_amazon_profile = find_matching_profile(&general_amazon_config, "https://www.amazon.com/gp/cart/view.html").unwrap();
        assert!(general_amazon_profile.is_some());
        assert_eq!(general_amazon_profile.unwrap().profile_directory, "Profile 3");
    }


    #[test]
    fn test_find_profile_default() {
        let config = create_test_config();
        let profile = find_matching_profile(&config, "https://unknownsite.com").unwrap();
        assert!(profile.is_none());
    }

    #[test]
    fn test_find_profile_no_default_in_config() {
        let mut config = create_test_config();
        config.default_profile = None;
        let profile = find_matching_profile(&config, "https://anotherunknown.org").unwrap();
        assert!(profile.is_none());
    }

    #[test]
    fn test_determine_chrome_executable_from_config() {
        let mut config = create_test_config();
        config.chrome_path = Some("/custom/path/to/chrome".to_string());
        assert_eq!(determine_chrome_executable_with_profile(&config, None), "/custom/path/to/chrome");
    }

    // Note: Testing the OS-dependent path existence for determine_chrome_executable
    // is harder in unit tests without mocking the filesystem.
    // These tests primarily cover the logic when chrome_path is or isn't in config.
    // For real path detection, integration tests or manual testing on target OS are better.

    #[test]
    fn test_profile_specific_chrome_path() {
        let mut config = create_test_config();
        config.profiles[0].chrome_path = Some("/usr/bin/google-chrome-beta".to_string());
        config.profiles[1].chrome_path = Some("/usr/bin/google-chrome-stable".to_string());
        
        let work_profile = find_matching_profile(&config, "https://github.com/user/repo").unwrap();
        assert!(work_profile.is_some());
        let work_chrome = determine_chrome_executable_with_profile(&config, work_profile.as_ref());
        assert_eq!(work_chrome, "/usr/bin/google-chrome-beta");
        
        let personal_profile = find_matching_profile(&config, "https://youtube.com/watch").unwrap();
        assert!(personal_profile.is_some());
        let personal_chrome = determine_chrome_executable_with_profile(&config, personal_profile.as_ref());
        assert_eq!(personal_chrome, "/usr/bin/google-chrome-stable");
        
        let shopping_profile = find_matching_profile(&config, "https://amazon.com").unwrap();
        assert!(shopping_profile.is_some());
        let shopping_chrome = determine_chrome_executable_with_profile(&config, shopping_profile.as_ref());
        // Should fall back to default detection since Shopping profile has no chrome_path
        assert!(!shopping_chrome.is_empty());
    }

    #[test]
    fn test_chrome_path_priority() {
        let mut config = create_test_config();
        config.chrome_path = Some("/usr/bin/global-chrome".to_string());
        config.profiles[0].chrome_path = Some("/usr/bin/profile-chrome".to_string());
        
        let work_profile = find_matching_profile(&config, "https://github.com/user/repo").unwrap();
        let chrome = determine_chrome_executable_with_profile(&config, work_profile.as_ref());
        // Profile-specific chrome_path should take precedence
        assert_eq!(chrome, "/usr/bin/profile-chrome");
        
        let personal_profile = find_matching_profile(&config, "https://youtube.com/watch").unwrap();
        let chrome = determine_chrome_executable_with_profile(&config, personal_profile.as_ref());
        // Should use global chrome_path when profile doesn't have one
        assert_eq!(chrome, "/usr/bin/global-chrome");
    }

    #[test]
    fn test_validate_config_default_profile_exists() {
        let config = Config {
            default_profile: Some("NonExistent".to_string()),
            profiles: vec![
                ProfileMapping {
                    name: "Work".to_string(),
                    profile_directory: "Profile 1".to_string(),
                    url_patterns: vec!["work.com".to_string()],
                    chrome_path: None,
                    browser: Browser::Chromium,
                }
            ],
            chrome_path: None,
        };
        
        let result = validate_config(&config);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("Default profile 'NonExistent' not found"));
    }

    #[test]
    fn test_resolve_launch_command_default() {
        let config_content = r#"
            default_profile = "Personal"
            
            [[profiles]]
            name = "Work"
            profile_directory = "Profile 1"
            url_patterns = ["work.com"]
            chrome_path = "/usr/bin/google-chrome"
            
            [[profiles]]
            name = "Personal"
            profile_directory = "Default"
            chrome_path = "/usr/bin/vivaldi"
            url_patterns = []
        "#;
        
        let config = parse_config(config_content).unwrap();
        
        // URL that matches Work profile
        let command = resolve_launch_command(&config, "https://work.com").unwrap();
        assert_eq!(command.args[0], "--profile-directory=Profile 1");
        assert_eq!(command.program, "/usr/bin/google-chrome");
        
        // URL that doesn't match - should use default profile (Personal)
        let command = resolve_launch_command(&config, "https://google.com").unwrap();
        assert_eq!(command.args[0], "--profile-directory=Default");
        assert_eq!(command.program, "/usr/bin/vivaldi");
    }

    #[test]
    fn test_resolve_launch_command_no_default() {
        let config_content = r#"
            [[profiles]]
            name = "Work"
            profile_directory = "Profile 1"
            url_patterns = ["work.com"]
            chrome_path = "/usr/bin/google-chrome"
        "#;
        
        let config = parse_config(config_content).unwrap();
        
        // URL that doesn't match and no default_profile - should use fallback
        let command = resolve_launch_command(&config, "https://google.com").unwrap();
        assert_eq!(command.args[0], "--profile-directory=Default");
        // executable will be auto-detected Chrome path (varies by system)
        assert!(!command.program.is_empty());
    }

    #[test]
    fn test_validate_config_default_profile_with_patterns() {
        let config = Config {
            default_profile: Some("Personal".to_string()),
            profiles: vec![
                ProfileMapping {
                    name: "Personal".to_string(),
                    profile_directory: "Default".to_string(),
                    url_patterns: vec!["personal.com".to_string()], // Should warn
                    chrome_path: Some("/usr/bin/vivaldi".to_string()),
                    browser: Browser::Chromium,
                }
            ],
            chrome_path: None,
        };
        
        // Should succeed but produce warning
        let result = validate_config(&config);
        assert!(result.is_ok());
    }

    fn launch_test_config() -> Config {
        parse_config(r#"
            default_profile = "Personal"
            chrome_path = "/usr/bin/global-chrome"

            [[profiles]]
            name = "Work"
            profile_directory = "Profile 1"
            url_patterns = ["github.com/acme"]

            [[profiles]]
            name = "Firefox"
            browser = "firefox"
            profile_directory = "default-release"
            chrome_path = "/usr/bin/firefox"
            url_patterns = ["github.com"]

            [[profiles]]
            name = "FirefoxNoPath"
            browser = "firefox"
            profile_directory = "default"
            url_patterns = ["gitlab.com"]

            [[profiles]]
            name = "Personal"
            profile_directory = "Default"
            url_patterns = []
        "#).unwrap()
    }

    #[test]
    fn test_browser_defaults_to_chromium() {
        let config = launch_test_config();
        assert_eq!(config.profiles[0].browser, Browser::Chromium);
        assert_eq!(config.profiles[1].browser, Browser::Firefox);
    }

    #[test]
    fn test_launch_command_chromium_uses_profile_directory_flag() {
        let config = launch_test_config();
        let command = resolve_launch_command(&config, "https://github.com/acme/repo").unwrap();
        assert_eq!(command.program, "/usr/bin/global-chrome");
        assert_eq!(command.args, vec!["--profile-directory=Profile 1", "https://github.com/acme/repo"]);
    }

    #[test]
    fn test_launch_command_firefox_uses_profile_name_flag() {
        let config = launch_test_config();
        let command = resolve_launch_command(&config, "https://github.com/someone/repo").unwrap();
        assert_eq!(command.program, "/usr/bin/firefox");
        assert_eq!(command.args, vec!["-P", "default-release", "https://github.com/someone/repo"]);
    }

    #[test]
    fn test_launch_command_firefox_ignores_global_chrome_path() {
        let config = launch_test_config();
        let command = resolve_launch_command(&config, "https://gitlab.com/").unwrap();
        assert_eq!(command.program, "firefox");
        assert_eq!(command.args, vec!["-P", "default", "https://gitlab.com/"]);
    }

    #[test]
    fn test_launch_command_falls_back_to_default_profile() {
        let config = launch_test_config();
        let command = resolve_launch_command(&config, "https://example.com/").unwrap();
        assert_eq!(command.program, "/usr/bin/global-chrome");
        assert_eq!(command.args, vec!["--profile-directory=Default", "https://example.com/"]);
    }

    #[test]
    fn test_parse_config_rejects_unknown_browser() {
        let result = parse_config(r#"
            [[profiles]]
            name = "Safari"
            browser = "safari"
            profile_directory = "x"
            url_patterns = []
        "#);
        assert!(result.is_err());
    }
}
